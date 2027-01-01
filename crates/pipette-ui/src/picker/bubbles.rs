// SPDX-License-Identifier: GPL-2.0-or-later
//! The pickers' shared hover bubbles: one for the keycode of the tile under
//! the pointer, one for the whole macro, tap dance, combo, key override or
//! alt repeat key entry. Each opens after the pointer has stayed and closes at
//! once; neither takes the pointer.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::{
    App, AvailableSpace, Bounds, Context, ElementId, FontWeight, IntoElement, Pixels, Render, Role,
    SharedString, Size, Task, TestSupportExt as _, Window, div, point, px, relative, size,
};
use pipette_keycodes::KeycodeTable;

use super::entries::{Entries, EntryKind, HoverContent, hover_content};
use super::measured::Measured;
use super::placement::{Area, Layout, Measurement, Step, rows_per_column, step};
use crate::components::{Placed, RemStyled as _, Side, TooltipAlign, bubble_position, modal_open};
use crate::i18n;
use crate::metrics::{
    Elevation, LINE_XS, RADIUS_MD, REM_PX, TEXT_2XS, TEXT_XS, TOOLTIP_DELAY_MS, TOOLTIP_MAX_WIDTH,
    TOOLTIP_OFFSET_PX, VIEWPORT_MARGIN_PX, rem, space, to_pixels,
};
use crate::theme::ActivePalette as _;

/// Above every modal, popover and list, as the tooltips are.
const PRIORITY: usize = 1000;

/// A bubble that waits for the pointer to stay.
struct Dwell<T> {
    shown: Option<T>,
    pending: Option<Task<()>>,
    /// A target was entered by the pointer event being handled: the leave of
    /// the one before it, reported after, is not for the new one.
    entered: bool,
}

impl<T> Default for Dwell<T> {
    fn default() -> Self {
        Self { shown: None, pending: None, entered: false }
    }
}

trait Dwells: Sized + 'static {
    type Target: 'static;

    fn dwell(&mut self) -> &mut Dwell<Self::Target>;

    fn enter(&mut self, target: Self::Target, cx: &mut Context<Self>) {
        self.dwell().entered = true;
        let this = cx.entity();
        cx.defer(move |cx| this.update(cx, |this, _| this.dwell().entered = false));
        let delay = Duration::from_millis(TOOLTIP_DELAY_MS);
        self.dwell().pending = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            this.update(cx, |this, cx| {
                this.dwell().pending = None;
                this.dwell().shown = Some(target);
                cx.notify();
            })
            .ok();
        }));
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        if !self.dwell().entered {
            self.dwell().pending = None;
        }
        if self.dwell().shown.take().is_some() {
            cx.notify();
        }
    }
}

/// The style the bubbles share (`BUBBLE_BASE`).
fn surface(id: impl Into<ElementId>, window: &Window, cx: &App) -> gpui_kit::Stateful<gpui_kit::Div> {
    let palette = cx.palette();
    div()
        .id(id.into())
        .font_family(gpui_kit::component::ActiveTheme::theme(cx).font_family.clone())
        .text_size(TEXT_XS)
        .line_height(LINE_XS)
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.content)
        .whitespace_normal()
        .text_left()
        .px(space(2.5))
        .py(space(1.5))
        .rounded(RADIUS_MD)
        .border_rem(1.)
        .border_color(palette.edge)
        .bg(palette.surface_alt)
        .shadow(Elevation::Dropdown.shadows(window))
}

fn max_content() -> Size<AvailableSpace> {
    size(AvailableSpace::MaxContent, AvailableSpace::MaxContent)
}

// ---------- The keycode bubble ----------

struct KeycodeTarget {
    name: SharedString,
    description: Option<SharedString>,
    bounds: Bounds<Pixels>,
    modal: bool,
    /// The full text of a line that is cut off, left aligned with it.
    detail: bool,
}

/// The bubble of the key under the pointer: its name, and what it does.
pub struct KeycodeBubble {
    id: ElementId,
    dwell: Dwell<KeycodeTarget>,
}

impl Dwells for KeycodeBubble {
    type Target = KeycodeTarget;

    fn dwell(&mut self) -> &mut Dwell<KeycodeTarget> {
        &mut self.dwell
    }
}

impl KeycodeBubble {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self { id: id.into(), dwell: Dwell::default() }
    }

    /// Shows the keycode over `bounds` (the target's, in the window) once the
    /// pointer has stayed.
    pub fn show(
        &mut self,
        name: impl Into<SharedString>,
        description: Option<String>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = KeycodeTarget {
            name: name.into(),
            description: description.filter(|text| !text.is_empty()).map(Into::into),
            bounds,
            modal: modal_open(window, cx),
            detail: false,
        };
        self.enter(target, cx);
    }

    /// Shows the whole of a cut line over `bounds` once the pointer has
    /// stayed.
    pub(super) fn show_detail(
        &mut self,
        text: impl Into<SharedString>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = KeycodeTarget {
            name: text.into(),
            description: None,
            bounds,
            modal: modal_open(window, cx),
            detail: true,
        };
        self.enter(target, cx);
    }

    pub fn hide(&mut self, cx: &mut Context<Self>) {
        self.leave(cx);
    }

    /// The name shown, while the bubble is on screen.
    pub fn shown(&self) -> Option<&SharedString> {
        self.dwell.shown.as_ref().map(|target| &target.name)
    }
}

impl Render for KeycodeBubble {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let covered = |target: &&KeycodeTarget| !target.modal && modal_open(window, cx);
        let Some(target) = self.dwell.shown.as_ref().filter(|target| !covered(target)) else {
            return div().into_any_element();
        };
        let (name, description, bounds) = (target.name.clone(), target.description.clone(), target.bounds);
        let detail = target.detail;
        let id = self.id.clone();
        Measured::new(PRIORITY, move |window, cx| {
            let palette = cx.palette();
            let spoken = match &description {
                Some(description) => SharedString::from(format!("{name} {description}")),
                None => name.clone(),
            };
            let first = if detail {
                div().whitespace_nowrap().child(name)
            } else {
                div()
                    .text_size(TEXT_2XS)
                    .line_height(relative(1.375))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(palette.content_muted)
                    .whitespace_nowrap()
                    .child(name)
            };
            let mut bubble = surface(id, window, cx)
                .test_support()
                .role(Role::Tooltip)
                .aria_label(spoken)
                .when(!detail, |this| this.max_w(TOOLTIP_MAX_WIDTH))
                .child(first)
                .children(description.map(|text| div().whitespace_nowrap().child(text)))
                .into_any_element();
            let measured = bubble.layout_as_root(max_content(), window, cx);
            let placed = Placed {
                side: Side::Top,
                align: if detail { TooltipAlign::Start } else { TooltipAlign::Center },
                offset: to_pixels(TOOLTIP_OFFSET_PX, window),
                margin: to_pixels(VIEWPORT_MARGIN_PX, window),
            };
            let area = crate::shell::content_bounds(window, cx);
            Some((bubble, bubble_position(bounds, measured, placed, area)))
        })
        .into_any_element()
    }
}

// ---------- The entry bubble ----------

#[derive(Clone, Copy)]
struct EntryTarget {
    kind: EntryKind,
    index: usize,
    bounds: Bounds<Pixels>,
    /// The window's size at the hover: a resize makes the place stale.
    window: Size<Pixels>,
    modal: bool,
}

/// What an [`EntryBubble`] reads its entry from.
#[derive(Clone)]
pub struct EntrySource {
    pub table: Arc<KeycodeTable>,
    pub entries: Entries,
    /// The keyboard's "Fav Hover Details" setting.
    pub enabled: bool,
}

/// The bubble showing a whole entry beside its tile or key.
pub struct EntryBubble {
    id: ElementId,
    source: EntrySource,
    dwell: Dwell<EntryTarget>,
    /// The columns of the last frame, for tests.
    columns: usize,
}

impl Dwells for EntryBubble {
    type Target = EntryTarget;

    fn dwell(&mut self) -> &mut Dwell<EntryTarget> {
        &mut self.dwell
    }
}

impl EntryBubble {
    pub fn new(id: impl Into<ElementId>, source: EntrySource) -> Self {
        Self { id: id.into(), source, dwell: Dwell::default(), columns: 0 }
    }

    /// Takes the entries in effect. An entry that is shown follows its edits
    /// and closes once it has nothing to show.
    pub fn set_source(&mut self, source: EntrySource, cx: &mut Context<Self>) {
        self.source = source;
        if !self.source.enabled {
            self.dwell = Dwell::default();
        }
        cx.notify();
    }

    /// Shows the entry beside `bounds` once the pointer has stayed; closes for
    /// an entry with nothing to show.
    pub fn show(
        &mut self,
        kind: EntryKind,
        index: usize,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.source.enabled || !self.source.entries.configured(kind, index) {
            self.hide(cx);
            return;
        }
        let window_size = window.viewport_size();
        let target = EntryTarget { kind, index, bounds, window: window_size, modal: modal_open(window, cx) };
        self.enter(target, cx);
    }

    pub fn hide(&mut self, cx: &mut Context<Self>) {
        self.leave(cx);
    }

    /// The entry on screen.
    pub fn shown(&self) -> Option<(EntryKind, usize)> {
        self.dwell.shown.map(|target| (target.kind, target.index))
    }

    /// The columns the bubble was last drawn in.
    pub fn columns(&self) -> usize {
        self.columns
    }
}

/// The list or table of the bubble in `columns` columns. A table's field
/// names take `label_width`.
fn columns_of(
    content: &HoverContent,
    columns: usize,
    label_width: Option<Pixels>,
    cx: &App,
) -> gpui_kit::Div {
    let muted = cx.palette().content_muted;
    let per_column = rows_per_column(content.rows.len(), columns);
    let row = |(label, value): &(String, String)| {
        div()
            .flex()
            .items_start()
            .gap(space(if content.table { 3. } else { 1.5 }))
            .child(
                div()
                    .flex_none()
                    .map(|this| match label_width {
                        Some(width) => this.w(width).whitespace_nowrap(),
                        None => this.w(space(4.)),
                    })
                    .text_color(muted)
                    .child(SharedString::from(label.clone())),
            )
            .child(div().min_w_0().child(SharedString::from(value.clone())))
    };
    let column = |rows: &[(String, String)]| {
        div().flex().flex_col().max_w(TOOLTIP_MAX_WIDTH).children(rows.iter().map(row))
    };
    div().flex().items_start().gap(space(4.)).children(content.rows.chunks(per_column).map(column))
}

/// The widest field name of each table, so that values are aligned.
fn label_width(rows: &[(String, String)], window: &mut Window, cx: &App) -> Pixels {
    let font = gpui_kit::Font {
        family: gpui_kit::component::ActiveTheme::theme(cx).font_family.clone(),
        weight: FontWeight::MEDIUM,
        ..window.text_style().font()
    };
    let font_size = TEXT_XS.to_pixels(window.rem_size());
    let widths = rows.iter().map(|(label, _)| {
        let run = gpui_kit::TextRun {
            len: label.len(),
            font: font.clone(),
            color: gpui_kit::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let text = SharedString::from(label.clone());
        window.text_system().shape_line(text, font_size, &[run], None).width
    });
    widths.fold(px(0.), |widest, width| widest.max(width)).ceil()
}

impl Render for EntryBubble {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let target = self.dwell.shown.filter(|target| {
            target.window == window.viewport_size() && (target.modal || !modal_open(window, cx))
        });
        let content = target.and_then(|target| {
            let catalog = i18n::catalog(cx);
            let EntrySource { table, entries, enabled } = &self.source;
            let content = enabled
                .then(|| hover_content(catalog, table, entries, target.kind, target.index))
                .flatten()?;
            Some((target, content))
        });
        let Some((target, content)) = content else {
            return div().into_any_element();
        };
        let id = self.id.clone();
        let this = cx.entity().downgrade();
        Measured::new(PRIORITY, move |window, cx| {
            let zoom = f64::from(window.rem_size().as_f32() / REM_PX);
            let design = |value: Pixels| f64::from(value.as_f32()) / zoom;
            let area = crate::shell::content_bounds(window, cx);
            let anchor = Area {
                left: design(target.bounds.left() - area.left()),
                top: design(target.bounds.top() - area.top()),
                width: design(target.bounds.size.width),
                height: design(target.bounds.size.height),
            };
            let window_size = (design(area.size.width), design(area.size.height));
            let max_height = area.size.height - to_pixels(2. * VIEWPORT_MARGIN_PX, window);
            let max_width = area.size.width - to_pixels(2. * VIEWPORT_MARGIN_PX, window);
            // Padding, border and the heading line.
            let chrome = 6. * 2. + 1. * 2. + 10. * 1.375;
            let title = SharedString::from(content.title.clone());
            let label_width = content.table.then(|| label_width(&content.rows, window, cx));
            let spoken: Vec<String> = std::iter::once(content.title.clone())
                .chain(content.rows.iter().map(|(label, value)| format!("{label} {value}")))
                .collect();
            let spoken = SharedString::from(spoken.join(", "));
            let build = |columns: usize, window: &mut Window, cx: &mut App| {
                let muted = cx.palette().content_muted;
                surface(id.clone(), window, cx)
                    .test_support()
                    .role(Role::Tooltip)
                    .aria_label(spoken.clone())
                    .max_w(max_width)
                    .max_h(max_height)
                    .overflow_hidden()
                    .child(
                        div()
                            .text_size(TEXT_2XS)
                            .line_height(rem(13.75))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(muted)
                            .child(title.clone()),
                    )
                    .child(columns_of(&content, columns, label_width, cx))
                    .into_any_element()
            };
            let mut layout = Layout::default();
            loop {
                let columns = layout.columns;
                // The list alone, without the cap of the bubble.
                let mut list = columns_of(&content, columns, label_width, cx)
                    .font_family(gpui_kit::component::ActiveTheme::theme(cx).font_family.clone())
                    .text_size(TEXT_XS)
                    .line_height(LINE_XS)
                    .font_weight(FontWeight::MEDIUM)
                    .into_any_element();
                let list_size = list.layout_as_root(max_content(), window, cx);
                let mut bubble = build(columns, window, cx);
                let bubble_size = bubble.layout_as_root(max_content(), window, cx);
                let measured = Measurement {
                    anchor,
                    bubble: (design(bubble_size.width), design(bubble_size.height)),
                    list_height: design(list_size.height),
                    chrome,
                    window: window_size,
                    table_rows: content.table.then_some(content.rows.len()),
                };
                match step(layout, &measured) {
                    Step::Again(next) => layout = next,
                    Step::Done { columns: done, top, left } => {
                        if done != columns {
                            bubble = build(done, window, cx);
                            bubble.layout_as_root(max_content(), window, cx);
                        }
                        this.update(cx, |this, _| this.columns = done).ok();
                        let origin = area.origin + point(px((left * zoom) as f32), px((top * zoom) as f32));
                        return Some((bubble, origin));
                    }
                }
            }
        })
        .into_any_element()
    }
}
