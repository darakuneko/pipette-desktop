// SPDX-License-Identifier: GPL-2.0-or-later
//! The keymap editor (KeymapEditor.tsx): the keymap with undo, redo and the
//! scale beside it and the Menu button, and below it the layer list and the
//! picker's slot.

mod board;
mod card;
mod layers;
mod layout_panel;
mod picker_props;
mod picker_slot;
mod shows;
mod toolbar;
mod zoom_field;

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::base::ElementExt as _;
use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, AppContext as _, Bounds, Context, Entity,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render,
    StatefulInteractiveElement as _, StyleRefinement, Styled as _, Subscription, Window, div, px,
};
use pipette_session::{Mode, Snapshot};

use crate::assets::IconName;
use crate::components::{Popover, PopoverAlign, PopoverSide, RemStyled as _, Side, cached_view};
use crate::i18n::Translate as _;
use crate::keyboard::{
    AuxButton, FLASH_DURATION, Flash, KeyboardEvent, KeyboardProps, KeyboardView, Part, Slot, flash_opacity,
};
use crate::metrics::{RADIUS_XL, rem, space};
use crate::state::{MAX_SCALE, MIN_SCALE, Selected, app_state, drawn_slot, session_slot};
use crate::theme::ActivePalette as _;

use board::layer_props;
use card::Card;
use layers::{LayerPanel, layer_label};
use layout_panel::LayoutPanel;
use picker_slot::PickerSlot;
use shows::Shows;
use toolbar::{COLUMN_WIDTH, ToolButton};
use zoom_field::ScaleEdit;

/// What the pane and its drawing were last made from.
#[derive(Default, PartialEq)]
struct Drawn {
    session: Shows,
    layer: u8,
    layout: String,
    labels: u64,
    scale: f64,
    selected: Option<Selected>,
    multi: Vec<(u32, u32)>,
    picking: bool,
    flash: Option<Flash>,
}

/// The width of the Menu panel.
const PANEL_WIDTH: f32 = 380.;

pub struct KeymapPane {
    board: Entity<KeyboardView>,
    layer_panel: Entity<LayerPanel>,
    picker: Entity<PickerSlot>,
    menu: Entity<LayoutPanel>,
    menu_open: bool,
    menu_button: Bounds<Pixels>,
    scale_edit: Option<ScaleEdit>,
    /// The layer a press that may become a drag was made on.
    press_layer: u8,
    /// The connection and layer last shown, and how often the layer changed.
    shown: (u64, u8),
    layer_changes: u64,
    drawn: Option<Drawn>,
    _subscriptions: Vec<Subscription>,
}

impl KeymapPane {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let board = cx.new(|cx| KeyboardView::new("keymap-keyboard", KeyboardProps::default(), window, cx));
        let layer_panel = cx.new(LayerPanel::new);
        let picker = cx.new(|cx| PickerSlot::new(window, cx));
        let menu = cx.new(|cx| LayoutPanel::new(window, cx));
        let state = app_state(cx);
        let (session, editor, labels) = (state.session.clone(), state.editor.clone(), state.labels.clone());
        let shown = (session.read(cx).snapshot().generation, editor.read(cx).layer());
        let subscriptions = vec![
            cx.observe_in(&session, window, |this, _, window, cx| this.follow(window, cx)),
            cx.observe_in(&editor, window, |this, _, window, cx| this.follow(window, cx)),
            cx.observe_in(&labels, window, |this, _, window, cx| this.follow(window, cx)),
            cx.subscribe(&board, |this, _, event: &KeyboardEvent, cx| this.event(event, cx)),
        ];
        let mut this = Self {
            board,
            layer_panel,
            picker,
            menu,
            menu_open: false,
            menu_button: Bounds::default(),
            scale_edit: None,
            press_layer: 0,
            shown,
            layer_changes: 0,
            drawn: None,
            _subscriptions: subscriptions,
        };
        this.follow(window, cx);
        this
    }

    fn snapshot(cx: &gpui_kit::App) -> Arc<Snapshot> {
        Arc::clone(app_state(cx).session.read(cx).snapshot())
    }

    /// The keymap drawing, for tests and tools.
    pub fn board(&self) -> &Entity<KeyboardView> {
        &self.board
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let snapshot = Self::snapshot(cx);
        let state = app_state(cx);
        let (editor, labels) = (state.editor.clone(), state.labels.clone());
        let layer = editor.read(cx).layer();
        if (snapshot.generation, layer) != self.shown {
            if snapshot.generation == self.shown.0 {
                self.layer_changes += 1;
            } else {
                self.menu_open = false;
                self.scale_edit = None;
            }
            self.shown = (snapshot.generation, layer);
        }
        let Some(keyboard) = &snapshot.keyboard else {
            self.menu_open = false;
            self.drawn = None;
            cx.notify();
            return;
        };
        let layout = snapshot.settings.as_ref().map_or_else(
            || editor.read(cx).local_layout().to_owned(),
            |s| s.prefs.keyboard_layout.to_string_lossy().into_owned(),
        );
        let pack = labels.update(cx, |labels, _| labels.pack(&layout));
        let editor = editor.read(cx);
        let scale = editor.keymap_scale(cx);
        let drawn = Drawn {
            session: Shows::of(&snapshot),
            layer,
            layout,
            labels: labels.read(cx).revision(),
            scale,
            selected: editor.selected(),
            multi: editor.multi().map(|key| (key.row, key.col)).collect(),
            picking: editor.has_picked(),
            flash: editor.flash().cloned(),
        };
        if self.drawn.as_ref() == Some(&drawn) {
            return;
        }
        self.drawn = Some(drawn);
        let mut props = layer_props(keyboard, layer, pack.as_deref(), scale, cx.t("editor.keymap.title"));
        if let Some(selected) = editor.selected() {
            props.marks.selected = Some(drawn_slot(selected.slot));
            props.marks.selected_mask_part = selected.mask_part;
        }
        props.marks.multi_selected = Arc::new(editor.multi().map(Slot::Key).collect::<HashSet<_>>());
        props.marks.flash = editor.flash().cloned();
        props.options.drag_swap = !editor.has_picked();
        self.board.update(cx, |board, cx| board.set_props(props, window, cx));
        cx.notify();
    }

    fn event(&mut self, event: &KeyboardEvent, cx: &mut Context<Self>) {
        let editor = app_state(cx).editor.clone();
        match *event {
            KeyboardEvent::Press { .. } => self.press_layer = editor.read(cx).layer(),
            KeyboardEvent::Click { slot, part, modifiers, .. } => {
                let inner = part == Part::Inner;
                match slot {
                    Slot::Key(pos) => {
                        editor.update(cx, |editor, cx| editor.click_key(pos, inner, modifiers, cx));
                    }
                    Slot::Encoder(_) => {
                        if let Some(slot) = session_slot(slot) {
                            editor.update(cx, |editor, cx| editor.click_encoder(slot, inner, cx));
                        }
                    }
                }
            }
            // The key popover is not joined to the keymap: a double click selects.
            KeyboardEvent::DoubleClick { slot, part, .. } => {
                if let Some(slot) = session_slot(slot) {
                    editor.update(cx, |editor, cx| editor.select_slot(slot, part == Part::Inner, cx));
                }
            }
            KeyboardEvent::AuxClick { slot, button: AuxButton::Middle, .. } => {
                if let Some(slot) = session_slot(slot) {
                    editor.update(cx, |editor, cx| editor.undo_at(slot, cx));
                }
            }
            KeyboardEvent::BackgroundClick { modifiers } if !modifiers.ctrl && !modifiers.shift => {
                editor.update(cx, |editor, cx| editor.deselect(cx));
            }
            KeyboardEvent::Swap { from, to } => {
                let (Some(from), Some(to)) = (session_slot(from), session_slot(to)) else { return };
                let layer = self.press_layer;
                // A layer switched during the drag keeps the drop from writing.
                if layer == editor.read(cx).layer() {
                    editor.update(cx, |editor, cx| editor.swap(layer, from, to, cx));
                }
            }
            _ => {}
        }
    }

    fn deselect(modifiers: gpui_kit::Modifiers, cx: &mut gpui_kit::App) {
        if !modifiers.control && !modifiers.shift && !modifiers.platform {
            let editor = app_state(cx).editor.clone();
            editor.update(cx, |editor, cx| editor.deselect(cx));
        }
    }

    fn toolbar(&self, snapshot: &Snapshot, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let editor = app_state(cx).editor.clone();
        let scale = editor.read(cx).keymap_scale(cx);
        let history = |id: &'static str, icon: IconName, key: &str, disabled: bool, cx: &gpui_kit::App| {
            ToolButton { id, icon, label: cx.t(key), active: false, disabled, side: Side::Right }
        };
        let undo = history(
            "undo-button",
            IconName::Undo2,
            "editor.keymap.undo",
            snapshot.history.undo.is_none(),
            cx,
        )
        .render({
            let editor = editor.clone();
            move |_, _, cx| editor.update(cx, |editor, cx| editor.undo(None, cx))
        });
        let redo = history(
            "redo-button",
            IconName::Redo2,
            "editor.keymap.redo",
            snapshot.history.redo.is_none(),
            cx,
        )
        .render({
            let editor = editor.clone();
            move |_, _, cx| editor.update(cx, |editor, cx| editor.redo(cx))
        });
        let zoom =
            |id: &'static str, icon: IconName, key: &str, by: f64, disabled: bool, cx: &gpui_kit::App| {
                let editor = editor.clone();
                history(id, icon, key, disabled, cx).render(move |_, _, cx| {
                    editor.update(cx, |editor, cx| {
                        let scale = editor.keymap_scale(cx);
                        editor.set_keymap_scale(scale + by, cx);
                    });
                })
            };
        let zoom_in =
            zoom("zoom-in-button", IconName::ZoomIn, "editor.keymap.zoomIn", 0.1, scale >= MAX_SCALE, cx);
        let zoom_out =
            zoom("zoom-out-button", IconName::ZoomOut, "editor.keymap.zoomOut", -0.1, scale <= MIN_SCALE, cx);
        let display = self.scale_display(scale, cx);
        div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .items_center()
            .self_stretch()
            .gap(space(3.))
            .w(rem(COLUMN_WIDTH))
            .child(undo)
            .child(redo)
            .child(div().flex_1())
            .child(zoom_in)
            .child(display)
            .child(zoom_out)
            .child(div().flex_1())
    }

    fn menu_column(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let entity = cx.entity();
        let button = ToolButton {
            id: "menu-button",
            icon: IconName::SlidersHorizontal,
            label: cx.t("editorSettings.title"),
            active: self.menu_open,
            disabled: false,
            side: Side::Left,
        }
        .render(cx.listener(|this, _, _, cx| {
            // A click in the keymap's row deselects; opening the menu keeps
            // the selection.
            cx.stop_propagation();
            this.menu_open = !this.menu_open;
            cx.notify();
        }));
        div().flex_shrink_0().flex().flex_col().items_center().w(rem(COLUMN_WIDTH)).child(
            div().child(button).on_prepaint(move |bounds, _, cx| {
                entity.update(cx, |this, cx| {
                    if this.menu_button != bounds {
                        this.menu_button = bounds;
                        cx.notify();
                    }
                });
            }),
        )
    }

    fn menu_popover(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.menu_open {
            return None;
        }
        let palette = cx.palette();
        let rem_size = window.rem_size();
        // Below its button, with its right and bottom edges on the palette's:
        // inside the editor's padding and above the status bar.
        let below = self.menu_button.bottom() + px(4.);
        let viewport = window.viewport_size();
        let height = (viewport.height - below - rem(52.).to_pixels(rem_size)).max(px(200.));
        let mut anchor = self.menu_button;
        anchor.size.width = viewport.width - space(4.).to_pixels(rem_size) - anchor.origin.x;
        let close = cx.listener(|this, _: &(), _, cx| {
            this.menu_open = false;
            cx.notify();
        });
        let popover = Popover::new("overlay-panel", cx.t("editorSettings.title"), anchor)
            .side(PopoverSide::Below)
            .align(PopoverAlign::End)
            .on_close(move |window, cx| close(&(), window, cx))
            .w(rem(PANEL_WIDTH))
            .h(height)
            .overflow_hidden()
            .bg(palette.surface_alt)
            .child(self.menu.clone());
        Some(popover.into_any_element())
    }

    /// The accent ring shown once when the layer on screen changes.
    fn layer_ring(&self, cx: &gpui_kit::App) -> Option<AnyElement> {
        if self.layer_changes == 0 {
            return None;
        }
        let palette = cx.palette();
        let ring = div()
            .absolute()
            .top(rem(-2.))
            .right(rem(-2.))
            .bottom(rem(-2.))
            .left(rem(-2.))
            .rounded(RADIUS_XL)
            .border_rem(2.)
            .border_color(palette.accent)
            .with_animation(
                ("layer-flash", self.layer_changes),
                Animation::new(FLASH_DURATION),
                |ring, delta| {
                    let elapsed = Duration::from_secs_f32(FLASH_DURATION.as_secs_f32() * delta);
                    ring.opacity(flash_opacity(elapsed).unwrap_or(0.))
                },
            );
        Some(ring.into_any_element())
    }
}

impl Render for KeymapPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let snapshot = Self::snapshot(cx);
        let Some(keyboard) = snapshot.keyboard.clone() else {
            let loading = cx.t("common.loading");
            return div().p(space(4.)).text_color(cx.palette().content_muted).child(loading);
        };
        let editor = app_state(cx).editor.clone();
        let layer = editor.read(cx).layer();
        let names = keyboard.layer_names();
        let label = layer_label(&names, usize::from(layer), cx);
        let selected = editor.read(cx).selected().and_then(|selected| {
            let code = keyboard.keycode_of(layer, selected.slot)?;
            let place = match selected.slot {
                pipette_session::Slot::Key { row, col } => format!("[{row},{col}]"),
                pipette_session::Slot::Encoder { index, direction } => {
                    format!("Enc {index} {}", if direction == 0 { "CW" } else { "CCW" })
                }
            };
            Some((place, keyboard.table.serialize(code)))
        });
        let ring = self.layer_ring(cx);
        let card = Card { id: "primary-pane", layer_label: label, label_color: None, selected }.render(
            &self.board,
            |event, _, cx| Self::deselect(event.modifiers(), cx),
            ring,
            window,
            cx,
        );
        let toolbar = self.toolbar(&snapshot, cx);
        let menu_column = self.menu_column(cx);
        let surface = div().flex_1().min_w_0().flex().justify_center().overflow_hidden().child(card);
        let top = div()
            .id("keymap-row")
            .flex()
            .flex_shrink_0()
            .items_start()
            .gap(space(2.))
            .on_click(|event, _, cx| Self::deselect(event.modifiers(), cx))
            .child(toolbar)
            .child(surface)
            .child(menu_column);
        let layers = keyboard.layers() > 1
            && snapshot
                .connection
                .mode()
                .is_some_and(|m| m != Mode::Device || keyboard.capabilities(m).edit_keymap);
        let layer_panel = layers.then(|| {
            let open = editor.read(cx).layer_panel_open(cx);
            let width = if open { rem(176.) } else { rem(COLUMN_WIDTH) };
            cached_view(&self.layer_panel, StyleRefinement::default().flex_none().w(width).h_full(), window)
        });
        let picker =
            cached_view(&self.picker, StyleRefinement::default().flex_1().min_w_0().h_full(), window);
        let bottom = div().flex().flex_1().min_h_0().gap(space(2.)).children(layer_panel).child(picker);
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(space(3.))
            .child(top)
            .child(bottom)
            .children(self.menu_popover(window, cx))
    }
}
