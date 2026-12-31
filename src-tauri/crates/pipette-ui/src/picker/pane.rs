// SPDX-License-Identifier: GPL-2.0-or-later
//! The content of one tab: a view of its own, drawn from its last frame while
//! nothing of it changes, with its own scroll position.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::base::{ElementExt as _, Scrollbar, ScrollbarMode};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, Context, ElementId, Entity, IntoElement, Pixels, Rems, Render, ScrollHandle,
    SharedString, TestSupportExt as _, WeakEntity, Window, div, relative,
};

use super::bubbles::{EntryBubble, KeycodeBubble};
use super::content::{ContentOptions, Face, Keyboard, TabContent, Tile, tab_content};
use super::entries::{EntryKind, TILE_COLUMNS, macro_fit_lines};
use super::entry_grid::{EntryGrid, entry_grid};
use super::labels::tooltip_text;
use super::layouts::{CELL_GAP, CELL_PITCH};
use super::stepped::{Stepped, clicked_inside};
use super::view::{Picker, PickerProps};
use crate::components::{child_id, sideways};
use crate::i18n::{self, Translate as _};
use crate::keyboard::{KeycodeTile, TileEvent, TileHalf, TileHandler, TileState};
use crate::metrics::{KEY_SIZE, LINE_XS, REM_PX, TEXT_XS, rem, space};
use crate::theme::{ActivePalette as _, color::with_alpha};

pub(super) struct Pane {
    tab: SharedString,
    picker: WeakEntity<Picker>,
    props: Rc<PickerProps>,
    /// The width of the content in design pixels.
    width: f64,
    content: Option<Rc<TabContent>>,
    scroll: ScrollHandle,
    /// Sideways, of the drawn keyboard.
    layout_scroll: ScrollHandle,
    keycode_bubble: Entity<KeycodeBubble>,
    entry_bubble: Entity<EntryBubble>,
    /// The L-shaped tile under the pointer.
    stepped_hover: Option<ElementId>,
    renders: u64,
}

/// What the tiles of one frame report to.
struct Targets {
    faces: RefCell<HashMap<ElementId, Tile>>,
}

fn state(props: &PickerProps, face: &Face) -> TileState {
    TileState {
        selected: props.selected.contains(&face.index),
        highlighted: props.highlighted.contains(face.keycode.qmk_id.as_ref()),
        remapped: face.remapped,
    }
}

impl Pane {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        tab: SharedString,
        picker: WeakEntity<Picker>,
        props: Rc<PickerProps>,
        width: f64,
        keycode_bubble: Entity<KeycodeBubble>,
        entry_bubble: Entity<EntryBubble>,
    ) -> Self {
        Self {
            tab,
            picker,
            props,
            width,
            content: None,
            scroll: ScrollHandle::new(),
            layout_scroll: ScrollHandle::new(),
            keycode_bubble,
            entry_bubble,
            stepped_hover: None,
            renders: 0,
        }
    }

    pub(super) fn set_props(&mut self, props: Rc<PickerProps>, cx: &mut Context<Self>) {
        self.props = props;
        self.content = None;
        cx.notify();
    }

    pub(super) fn renders(&self) -> u64 {
        self.renders
    }

    fn content(&mut self) -> Rc<TabContent> {
        let (props, tab, width) = (&self.props, &self.tab, self.width);
        self.content
            .get_or_insert_with(|| {
                let options = ContentOptions {
                    table: &props.table,
                    mask_only: props.mask_only,
                    lm_mode: props.lm_mode,
                    split: props.split,
                    view: props.view,
                    labels: props.labels.as_deref(),
                };
                Rc::new(tab_content(&options, tab, width))
            })
            .clone()
    }

    fn resize(&mut self, width: f64, cx: &mut Context<Self>) {
        if (self.width - width).abs() < 0.25 {
            return;
        }
        self.width = width;
        self.content = None;
        self.picker.update(cx, |picker, _| picker.set_pane_width(width)).ok();
        cx.notify();
    }

    /// One handler for every tile of the pane.
    fn handler(&self, targets: Rc<Targets>) -> TileHandler {
        let picker = self.picker.clone();
        let bubble = self.keycode_bubble.clone();
        Rc::new(move |id, event, window, cx| {
            let face = |half: Option<TileHalf>| {
                let faces = targets.faces.borrow();
                Some(match (faces.get(id)?, half) {
                    (Tile::Split { shifted, .. }, Some(TileHalf::Shifted)) => shifted.clone(),
                    (tile, _) => tile.base().clone(),
                })
            };
            match event {
                TileEvent::Click { half, modifiers } => {
                    // The press is the tile's, not the picker's background.
                    cx.stop_propagation();
                    let (Some(face), modifiers) = (face(*half), *modifiers) else { return };
                    picker.update(cx, |picker, cx| picker.click(&face, modifiers, cx)).ok();
                }
                TileEvent::DoubleClick { half } => {
                    let Some(face) = face(*half) else { return };
                    picker.update(cx, |picker, cx| picker.double_click(&face.keycode, cx)).ok();
                }
                TileEvent::HoverStart { half, bounds } => {
                    let Some(face) = face(*half) else { return };
                    let keycode = face.described;
                    let text = tooltip_text(i18n::catalog(cx), &keycode);
                    bubble.update(cx, |bubble, cx| {
                        bubble.show(keycode.qmk_id.to_string(), text, *bounds, window, cx);
                    });
                }
                TileEvent::HoverEnd { .. } => bubble.update(cx, KeycodeBubble::hide),
            }
        })
    }

    fn tile(
        &self,
        tile: &Tile,
        width: Rems,
        height: Rems,
        targets: &Targets,
        handler: &TileHandler,
    ) -> KeycodeTile {
        // A keycode listed twice in one tab needs ids of its own.
        let name = format!("pick-{}", tile.base().keycode.qmk_id);
        let mut id = ElementId::Name(name.clone().into());
        let mut faces = targets.faces.borrow_mut();
        let mut copy = 1;
        while faces.contains_key(&id) {
            copy += 1;
            id = ElementId::Name(format!("{name}-{copy}").into());
        }
        faces.insert(id.clone(), tile.clone());
        let element = match tile {
            Tile::One(face) => KeycodeTile::new(id, face.label.clone()).state(state(&self.props, face)),
            Tile::Split { base, shifted } => {
                KeycodeTile::split(id, shifted.label.clone(), base.label.clone())
                    .half_state(TileHalf::Shifted, state(&self.props, shifted))
                    .half_state(TileHalf::Base, state(&self.props, base))
            }
        };
        element.size(width, height).on_event(handler.clone())
    }

    fn grid(&self, tiles: &[Tile], targets: &Targets, handler: &TileHandler) -> gpui_kit::Div {
        div()
            .flex()
            .flex_wrap()
            .gap(space(1.))
            .children(tiles.iter().map(|tile| self.tile(tile, KEY_SIZE, KEY_SIZE, targets, handler)))
    }

    fn stepped(&self, tile: &Tile, outline: super::layouts::Outline, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let face = tile.base().clone();
        let id = ElementId::Name(format!("pick-{}", face.keycode.qmk_id).into());
        let tile_state = state(&self.props, &face);
        let hovered = self.stepped_hover.as_ref() == Some(&id);
        let fill = if tile_state.selected {
            with_alpha(palette.accent, 0.2)
        } else if hovered {
            palette.picker_item_hover
        } else if tile_state.highlighted {
            with_alpha(palette.accent, 0.1)
        } else {
            palette.picker_item_bg
        };
        let text = if tile_state.selected || tile_state.highlighted {
            palette.accent
        } else if tile_state.remapped {
            palette.key_label_remap
        } else {
            palette.picker_item_text
        };
        let area = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let label: SharedString = face.label.clone().into();
        let element = Stepped { id: id.clone(), label, outline, fill, text, area: area.clone() }.element(cx);
        let picker = self.picker.clone();
        let bubble = self.keycode_bubble.clone();
        let (click_face, click_area, hover_id, hover_area) = (face.clone(), area.clone(), id, area.clone());
        element
            .on_click(move |event, _, cx| {
                if !clicked_inside(event, click_area.get(), &outline) {
                    return;
                }
                cx.stop_propagation();
                let modifiers = event.modifiers().into();
                let count = event.click_count();
                picker
                    .update(cx, |picker, cx| {
                        picker.click(&click_face, modifiers, cx);
                        if count == 2 {
                            picker.double_click(&click_face.keycode, cx);
                        }
                    })
                    .ok();
            })
            .on_hover(cx.listener(move |pane, hovered: &bool, window, cx| {
                pane.stepped_hover = hovered.then(|| hover_id.clone());
                if *hovered {
                    let keycode = face.described.clone();
                    let text = tooltip_text(i18n::catalog(cx), &keycode);
                    bubble.update(cx, |bubble, cx| {
                        let name = keycode.qmk_id.to_string();
                        bubble.show(name, text, hover_area.get(), window, cx);
                    });
                } else {
                    bubble.update(cx, KeycodeBubble::hide);
                }
                cx.notify();
            }))
            .test_support()
            .into_any_element()
    }

    fn keyboard(
        &self,
        keyboard: &Keyboard,
        targets: &Targets,
        handler: &TileHandler,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let dim = cx.palette().surface_dim;
        let (columns, rows) = keyboard.layout.grid();
        let span = |cells: u32| rem((f64::from(cells) * CELL_PITCH - CELL_GAP) as f32);
        let at = |cell: u32| rem((f64::from(cell) * CELL_PITCH) as f32);
        let cells = keyboard.cells.iter().map(|cell| {
            let key = &keyboard.layout.keys[cell.key];
            let (width, height) = (span(key.column_span), span(key.row_span));
            let place = div().absolute().left(at(key.column)).top(at(key.row)).w(width).h(height);
            match (&cell.tile, key.outline) {
                (None, _) => place.child(div().size_full().rounded(rem(6.)).bg(dim).opacity(0.3)),
                (Some(tile), Some(outline)) => place.child(self.stepped(tile, outline, cx)),
                (Some(tile), None) => place.child(self.tile(tile, width, height, targets, handler)),
            }
        });
        let cells: Vec<_> = cells.collect();
        div().relative().flex_none().w(span(columns)).h(span(rows)).children(cells)
    }

    fn rows(
        &self,
        content: &TabContent,
        targets: &Targets,
        handler: &TileHandler,
        cx: &App,
    ) -> Vec<gpui_kit::Div> {
        let muted = cx.palette().content_muted;
        content
            .rows
            .iter()
            .map(|row| {
                div().flex().items_start().gap_x(space(3.)).children(row.iter().map(|block| {
                    div()
                        .min_w_0()
                        .child(
                            div()
                                .px(space(1.))
                                .pt(space(2.))
                                .pb(space(1.))
                                .text_size(TEXT_XS)
                                .line_height(LINE_XS)
                                .text_color(muted)
                                .child(cx.t(block.label_key)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(space(1.))
                                .children(block.sections.iter().map(|s| self.grid(s, targets, handler))),
                        )
                }))
            })
            .collect()
    }
}

impl Render for Pane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renders += 1;
        let content = self.content();
        let targets = Rc::new(Targets { faces: RefCell::default() });
        let handler = self.handler(targets.clone());
        let zoom = f64::from(window.rem_size().as_f32() / REM_PX);
        let entries = EntryKind::of_tab(&self.tab)
            .filter(|_| !self.props.lm_mode)
            .and_then(|kind| Some((kind, self.props.entries.count(kind)?)));

        // Rows stretch to the pane's width, so that their grids wrap in it.
        let mut body = div().w_full().flex().flex_col();
        if let Some((kind, count)) = entries {
            let fit = macro_fit_lines(self.width);
            let tile = (self.width - 4. * (TILE_COLUMNS - 1) as f64) / TILE_COLUMNS as f64;
            body = body.child(entry_grid(
                EntryGrid {
                    kind,
                    count,
                    fit,
                    size: tile.max(0.),
                    props: self.props.clone(),
                    picker: self.picker.clone(),
                    bubble: self.entry_bubble.clone(),
                },
                window,
                cx,
            ));
        }
        if let Some(keyboard) = &content.keyboard {
            let layout = self.keyboard(keyboard, &targets, &handler, cx).id("picker-layout").test_support();
            body = body.child(sideways("picker-layout-scroll".into(), &self.layout_scroll, layout));
            if !content.rows.is_empty() {
                let rows = self.rows(&content, &targets, &handler, cx);
                body = body.child(div().mt(space(1.)).flex().flex_col().children(rows));
            }
        } else {
            body = body.children(self.rows(&content, &targets, &handler, cx));
            // Entry tiles stand for the keycodes of a tab without groups.
            if entries.is_none() && !content.flat.is_empty() {
                body = body.child(self.grid(&content.flat, &targets, &handler).w_full());
            }
        }

        // Nothing before the width is known: the tiles would be laid out
        // another way for a frame, and one of them would take the pointer in a
        // place no tile is at.
        let body = if self.width > 0. { body } else { div().w_full() };
        let id = ElementId::Name(format!("picker-pane-{}", self.tab).into());
        let this = cx.entity().downgrade();
        let measure = div().w_full().child(body).on_prepaint(move |bounds, _, cx| {
            let width = f64::from(bounds.size.width.as_f32()) / zoom;
            let this = this.clone();
            cx.defer(move |cx| {
                this.update(cx, |pane, cx| pane.resize(width, cx)).ok();
            });
        });
        let scrollbar = child_id(&id, "scrollbar");
        div()
            .relative()
            .size_full()
            .line_height(relative(1.5))
            .child(
                div()
                    .id(id)
                    .test_support()
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(measure),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .child(Scrollbar::vertical(&self.scroll).id(scrollbar).mode(ScrollbarMode::Scrolling)),
            )
    }
}
