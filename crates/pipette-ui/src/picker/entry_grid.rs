// SPDX-License-Identifier: GPL-2.0-or-later
//! The square tiles of the Tap Dance, Macro, Combo, Key Override and Alt
//! Repeat Key tabs, twelve to a row.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::base::ElementExt as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Bounds, ClickEvent, ElementId, Entity, FontWeight, IntoElement, Pixels, Role, SharedString,
    TestSupportExt as _, TextRun, WeakEntity, Window, black, div, px, relative,
};

use super::bubbles::EntryBubble;
use super::entries::{EntryKind, EntryTile, TILE_COLUMNS, entry_tile};
use super::view::{Picker, PickerEvent, PickerProps};
use crate::components::RemStyled as _;
use crate::i18n::Translate as _;
use crate::metrics::{LINE_XS, RADIUS_MD, TEXT_3XS, TEXT_XS, rem, space};
use crate::theme::{ActivePalette as _, color::with_alpha};

pub(super) struct EntryGrid {
    pub(super) kind: EntryKind,
    pub(super) count: usize,
    /// The macro lines a tile holds.
    pub(super) fit: usize,
    /// The side of a tile in design pixels.
    pub(super) size: f64,
    pub(super) props: Rc<PickerProps>,
    pub(super) picker: WeakEntity<Picker>,
    pub(super) bubble: Entity<EntryBubble>,
}

/// The width the prefix column takes: that of the widest prefix.
fn prefix_width(lines: &[(String, String)], window: &mut Window, cx: &App) -> Pixels {
    let font = gpui_kit::Font {
        family: gpui_kit::component::ActiveTheme::theme(cx).font_family.clone(),
        weight: FontWeight::SEMIBOLD,
        ..window.text_style().font()
    };
    let size = TEXT_3XS.to_pixels(window.rem_size());
    let widths = lines.iter().map(|(prefix, _)| {
        let run = TextRun {
            len: prefix.len(),
            font: font.clone(),
            color: black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let text = SharedString::from(prefix.clone());
        window.text_system().shape_line(text, size, &[run], None).width
    });
    widths.fold(px(0.), |widest, width| widest.max(width)).ceil()
}

fn spoken(tile: &EntryTile, not_configured: &str) -> SharedString {
    let mut text = tile.name.clone();
    if !tile.configured {
        text.push(' ');
        text.push_str(not_configured);
    }
    for (prefix, value) in &tile.lines {
        text.push_str(&format!(" {prefix} {value}"));
    }
    text.into()
}

impl EntryGrid {
    fn tile(&self, index: usize, window: &mut Window, cx: &App) -> gpui_kit::AnyElement {
        let palette = cx.palette();
        let EntryGrid { kind, fit, size, .. } = *self;
        let tile = entry_tile(&self.props.table, &self.props.entries, kind, index, fit);
        let not_configured = cx.t("common.notConfigured");
        let id = ElementId::Name(format!("{}-{index}", kind.tile_prefix()).into());
        let secondary = palette.content_secondary;
        let faint = with_alpha(secondary, 0.6);
        let accent = palette.accent;
        let (border, fill, hover, text, weight) = match (tile.configured, tile.enabled) {
            (false, _) => (
                with_alpha(accent, 0.3),
                with_alpha(accent, 0.05),
                with_alpha(accent, 0.1),
                secondary,
                FontWeight::NORMAL,
            ),
            (true, false) => (
                with_alpha(accent, 0.5),
                with_alpha(accent, 0.1),
                with_alpha(accent, 0.15),
                with_alpha(accent, 0.7),
                FontWeight::SEMIBOLD,
            ),
            (true, true) => {
                (accent, with_alpha(accent, 0.2), with_alpha(accent, 0.3), accent, FontWeight::SEMIBOLD)
            }
        };

        let content = if tile.configured {
            let width = prefix_width(&tile.lines, window, cx);
            let more = (tile.more > 0).then(|| {
                let args = crate::i18n::Args::new().with("count", tile.more as f64);
                div()
                    .w_full()
                    .truncate()
                    .text_center()
                    .text_color(faint)
                    .child(cx.t_args("keycodes.macroMoreActions", &args))
            });
            div()
                .mt(space(3.))
                .w_full()
                .flex()
                .flex_col()
                .items_start()
                .overflow_hidden()
                .when(matches!(kind, EntryKind::TapDance), |this| this.gap(rem(1.)))
                .children(tile.lines.iter().map(|(prefix, value)| {
                    div()
                        .w_full()
                        .flex()
                        .gap(space(1.))
                        .child(
                            div()
                                .flex_none()
                                .w(width)
                                .whitespace_nowrap()
                                .text_color(faint)
                                .child(SharedString::from(prefix.clone())),
                        )
                        // One line, never wrapped.
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .truncate()
                                .child(SharedString::from(value.replace('\n', " "))),
                        )
                }))
                .children(more)
                .into_any_element()
        } else {
            div()
                .mt(space(3.))
                .w_full()
                .text_center()
                .text_color(faint)
                .child(not_configured.clone())
                .into_any_element()
        };

        let area = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let measure = area.clone();
        let mut element = div()
            .id(id)
            .role(Role::Button)
            .aria_label(spoken(&tile, &not_configured))
            .tab_index(0)
            .cursor_pointer()
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .items_start()
            .when(!tile.configured, |this| this.justify_center())
            .h(rem(size as f32))
            .p(space(1.))
            .pl(space(1.5))
            .rounded(RADIUS_MD)
            .border_rem(1.)
            .border_color(border)
            .bg(fill)
            .hover(move |style| style.bg(hover))
            .focus(|style| style.border_color(accent))
            .text_size(TEXT_3XS)
            .line_height(relative(1.375))
            .text_color(text)
            .font_weight(weight)
            .on_prepaint(move |bounds, _, _| measure.set(bounds))
            .child(
                div()
                    .absolute()
                    .top(space(0.5))
                    .left(space(1.))
                    .text_size(TEXT_XS)
                    .line_height(TEXT_XS)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(secondary)
                    .child(SharedString::from(tile.name.clone())),
            )
            .child(content);

        element = self.events(element, index, area);
        element.test_support().into_any_element()
    }

    fn events(
        &self,
        element: gpui_kit::Stateful<gpui_kit::Div>,
        index: usize,
        area: Rc<Cell<Bounds<Pixels>>>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let kind = self.kind;
        let picker = self.picker.clone();
        let bubble = self.bubble.clone();
        // A tap dance or macro tile picks its keycode; the others open their
        // editor.
        let keycode = match kind {
            EntryKind::Macro => self.props.table.find_keycode(&format!("M{index}")),
            EntryKind::TapDance => self.props.table.find_keycode(&format!("TD({index})")),
            _ => None,
        }
        .cloned();
        let opens = !matches!(kind, EntryKind::Macro | EntryKind::TapDance);
        let hover = self.props.entry_hover;
        element
            .on_click(move |event: &ClickEvent, _, cx| {
                cx.stop_propagation();
                let count = event.click_count();
                picker
                    .update(cx, |picker, cx| {
                        if opens {
                            cx.emit(PickerEvent::OpenEntry { kind, index });
                        } else if let Some(keycode) = &keycode {
                            picker.pick_entry(keycode, count, cx);
                        }
                    })
                    .ok();
            })
            .on_hover(move |hovered, window, cx| {
                if !hover {
                    return;
                }
                bubble.update(cx, |bubble, cx| {
                    if *hovered {
                        bubble.show(kind, index, area.get(), window, cx);
                    } else {
                        bubble.hide(cx);
                    }
                });
            })
    }
}

/// The grid of a kind, with the note below the tiles that open an editor.
pub(super) fn entry_grid(grid: EntryGrid, window: &mut Window, cx: &App) -> impl IntoElement + use<> {
    let note = !matches!(grid.kind, EntryKind::Macro | EntryKind::TapDance);
    let rows: Vec<_> = (0..grid.count)
        .collect::<Vec<_>>()
        .chunks(TILE_COLUMNS)
        .map(|row| {
            let tiles: Vec<_> = row.iter().map(|index| grid.tile(*index, window, cx)).collect();
            // Twelve places share the width of every row, so that rounding never
            // pushes the last tile out and a short row's tiles are as wide as the
            // rest. The tiles are inside them: a place of its own padding and
            // border would be wider than an empty one.
            let place = || div().flex_1().min_w_0();
            let empty = (row.len()..TILE_COLUMNS).map(|_| place());
            div()
                .flex()
                .w_full()
                .gap(space(1.))
                .children(tiles.into_iter().map(|tile| place().child(tile)))
                .children(empty)
        })
        .collect();
    let muted = cx.palette().content_muted;
    div().w_full().flex().flex_col().gap(space(1.)).children(rows).when(note, |this| {
        this.child(
            div()
                .mt(space(1.))
                .w_full()
                .text_right()
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .text_color(muted)
                .child(cx.t("keycodes.settingsNote")),
        )
    })
}
