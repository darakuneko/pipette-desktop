// SPDX-License-Identifier: GPL-2.0-or-later
//! The keymap editor (KeymapEditor.tsx): the keymap with undo, redo and the
//! scale beside it and the Menu button, and below it the layer list and the
//! picker's slot. A double click on a key opens the key popover on it.

mod board;
mod browse;
mod chrome;
mod dialog_entries;
mod dialog_favorites;
mod dialogs;
mod entry_hover;
mod favorites;
mod favorites_entry;
mod footers;
mod layers;
mod layout_panel;
mod lighting;
mod pack;
mod picker_props;
mod picker_slot;
mod popup;
mod preview;
mod preview_dialog;
mod qmk_dialog;
mod save_entry;
mod save_hub;
mod save_tab;
mod shows;
mod toolbar;
mod view_matrix;
mod watched;
mod zoom_field;

use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

use gpui_kit::base::ElementExt as _;
use gpui_kit::{
    AppContext as _, Bounds, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, Render, ScrollHandle, StatefulInteractiveElement as _, StyleRefinement, Styled as _,
    Subscription, Window, div,
};
use pipette_layout::MatrixPos;
use pipette_session::{KeyboardSettings, MatrixView, Mode, Snapshot};

pub(super) use watched::watched_layer;

use crate::components::{Card, cached_view, sideways};
use crate::i18n::{Args, Translate as _};
use crate::keyboard::{AuxButton, Flash, KeyboardEvent, KeyboardProps, KeyboardView, Part, Slot};
use crate::metrics::space;
use crate::picker::pack_state::PackTab;
use crate::picker::{EntryBubble, EntrySource, KeyPopover};
use crate::state::view_matrix::effective_cells;
use crate::state::{Selected, app_state, drawn_slot, session_slot};
use crate::theme::ActivePalette as _;
use pipette_keycodes::KeycodeTable;

use board::layer_props;
use dialogs::{Dialog, DialogRequest};
use layers::{Fold, LayerPanel, LayerPanelEvent, layer_label};
use layout_panel::{LayoutPanel, LayoutPanelEvent};
use picker_slot::PickerSlot;
use popup::Popup;
use preview::{Preview, Source};
use preview_dialog::PreviewDialog;
use shows::Shows;
use view_matrix::ViewMatrixDialog;
use zoom_field::ScaleField;

/// What the pane and its drawing were last made from.
#[derive(Default, PartialEq)]
struct Drawn {
    session: Shows,
    layer: u8,
    layout: String,
    labels: u64,
    scale: f64,
    /// Those kept by the editor, which no session change tells of.
    settings: Option<Arc<KeyboardSettings>>,
    selected: Option<Selected>,
    multi: Vec<(u32, u32)>,
    picking: bool,
    flash: Option<Flash>,
    /// The layer previewed and the key that keeps its legend.
    preview: Option<(u8, Option<(Slot, u8)>)>,
    /// The matrix, while the Key Tester shows it.
    tester: Option<Arc<MatrixView>>,
    /// The Key Label tab, and whether its dialog is open, writing or failed.
    pack: (Option<PackTab>, bool, bool, bool),
}

/// The width of the Menu panel.
const PANEL_WIDTH: f32 = 380.;

pub struct KeymapPane {
    board: Entity<KeyboardView>,
    surface_scroll: ScrollHandle,
    layer_panel: Entity<LayerPanel>,
    layer_fold: Fold,
    picker: Entity<PickerSlot>,
    menu: Entity<LayoutPanel>,
    menu_open: bool,
    menu_button: Bounds<Pixels>,
    /// Where the pane was last drawn to.
    pane_bottom: Pixels,
    scale: Entity<ScaleField>,
    preview: Preview,
    /// The preview's settings and the View Matrix, while one is open.
    preview_dialog: Option<(Entity<PreviewDialog>, Subscription)>,
    view_matrix: Option<(Entity<ViewMatrixDialog>, Subscription)>,
    popup: Option<Popup>,
    entry_bubble: Entity<EntryBubble>,
    /// The entry, macro or JSON dialog opened from the picker.
    dialog: Option<Dialog>,
    /// Where the double click that opens the popover was made.
    popup_anchor: Option<(Slot, Bounds<Pixels>)>,
    /// The layer a press that may become a drag was made on.
    press_layer: u8,
    /// The Key Tester was on when last looked.
    testing: bool,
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
        let scale = cx.new(|cx| ScaleField::new("scale-display", "scale-input", cx));
        let entry_bubble = cx.new(|_| {
            let table = Arc::new(KeycodeTable::default());
            EntryBubble::new(
                "keymap-entry-bubble",
                EntrySource { table, entries: Default::default(), enabled: false },
            )
        });
        let state = app_state(cx);
        let (session, editor, labels) = (state.session.clone(), state.editor.clone(), state.labels.clone());
        let shown = (session.read(cx).snapshot().generation, editor.read(cx).layer());
        let subscriptions =
            vec![
                cx.observe_in(&session, window, |this, _, window, cx| this.follow(window, cx)),
                cx.observe_in(&editor, window, |this, _, window, cx| this.follow(window, cx)),
                cx.observe_in(&labels, window, |this, _, window, cx| this.follow(window, cx)),
                cx.subscribe_in(&board, window, |this, _, event: &KeyboardEvent, window, cx| {
                    this.event(event, window, cx);
                }),
                cx.subscribe_in(&layer_panel, window, |this, _, event: &LayerPanelEvent, window, cx| {
                    match *event {
                        LayerPanelEvent::Hover(layer) => this.hover(Source::Panel(layer), window, cx),
                        LayerPanelEvent::HoverEnd => this.end_preview(window, cx),
                    }
                }),
                cx.subscribe_in(&menu, window, |this, _, event: &LayoutPanelEvent, window, cx| match event {
                    LayoutPanelEvent::OpenPreviewSettings => this.open_preview_settings(window, cx),
                    LayoutPanelEvent::OpenViewMatrix => this.open_view_matrix(window, cx),
                }),
                cx.subscribe_in(&picker, window, |this, _, request: &DialogRequest, window, cx| {
                    this.open_dialog(*request, window, cx);
                }),
                Self::deselect_on_escape(window, cx),
            ];
        let mut this = Self {
            board,
            surface_scroll: ScrollHandle::new(),
            layer_panel,
            layer_fold: Fold::default(),
            picker,
            menu,
            menu_open: false,
            menu_button: Bounds::default(),
            pane_bottom: Pixels::ZERO,
            scale,
            preview: Preview::default(),
            preview_dialog: None,
            view_matrix: None,
            popup: None,
            popup_anchor: None,
            dialog: None,
            entry_bubble,
            press_layer: 0,
            testing: false,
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

    /// Escape closes the popover and also drops the selection, although the
    /// popover takes the key for itself.
    fn deselect_on_escape(window: &Window, cx: &mut Context<Self>) -> Subscription {
        let window_id = window.window_handle().window_id();
        cx.intercept_keystrokes(move |event, window, cx| {
            let escape = event.keystroke.key == "escape" && !event.keystroke.modifiers.modified();
            if !escape || window.window_handle().window_id() != window_id {
                return;
            }
            let editor = app_state(cx).editor.clone();
            if editor.read(cx).popover().is_some() {
                editor.update(cx, |editor, cx| editor.deselect(cx));
            }
        })
    }

    fn open_preview_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dialog = cx.new(|cx| PreviewDialog::new(window, cx));
        let closed = cx.subscribe(&dialog, |this, _, _: &preview_dialog::Closed, cx| {
            this.preview_dialog = None;
            cx.notify();
        });
        self.preview_dialog = Some((dialog, closed));
        cx.notify();
    }

    /// Opens the View Matrix in place of the menu, with no key selected.
    fn open_view_matrix(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu_open = false;
        self.end_preview(window, cx);
        let editor = app_state(cx).editor.clone();
        editor.update(cx, |editor, cx| editor.deselect(cx));
        app_state(cx).session.read(cx).commands().set_matrix_tester(false);
        let dialog = cx.new(|cx| ViewMatrixDialog::new(window, cx));
        let closed = cx.subscribe(&dialog, |this, _, _: &view_matrix::Closed, cx| {
            this.view_matrix = None;
            cx.notify();
        });
        self.view_matrix = Some((dialog, closed));
        cx.notify();
    }

    /// The View Matrix's drawing while it is open, for tests and tools.
    pub fn view_matrix_board(&self, cx: &gpui_kit::App) -> Option<Entity<KeyboardView>> {
        self.view_matrix.as_ref().map(|(dialog, _)| dialog.read(cx).board().clone())
    }

    /// The open key popover, for tests and tools.
    pub fn popover(&self) -> Option<&Entity<KeyPopover>> {
        self.popup.as_ref().map(Popup::view)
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
                self.preview_dialog = None;
                self.view_matrix = None;
                self.scale.update(cx, |scale, cx| scale.cancel(cx));
            }
            self.shown = (snapshot.generation, layer);
        }
        // The View Matrix closes when the Key Tester comes on.
        let was_testing = std::mem::replace(&mut self.testing, snapshot.matrix.tester);
        if snapshot.matrix.tester && !was_testing {
            self.view_matrix = None;
        }
        let Some(keyboard) = &snapshot.keyboard else {
            self.menu_open = false;
            self.preview_dialog = None;
            self.view_matrix = None;
            self.popup = None;
            self.dialog = None;
            self.drawn = None;
            cx.notify();
            return;
        };
        let layout = snapshot.settings.as_ref().map_or_else(
            || editor.read(cx).local_layout().to_owned(),
            |s| s.prefs.keyboard_layout.to_string_lossy().into_owned(),
        );
        let pack = labels.update(cx, |labels, _| labels.pack(&layout));
        editor.update(cx, |editor, cx| editor.follow_pack(&layout, pack.as_deref(), cx));
        self.follow_popup(&snapshot, &layout, pack.as_deref(), window, cx);
        self.follow_dialog(window, cx);
        self.follow_entry_bubble(&snapshot, cx);
        self.follow_preview(window, cx);
        let preview = self.preview().map(|target| (target.layer, target.kept()));
        let editor = editor.read(cx);
        let scale = editor.keymap_scale(cx);
        let drawn = Drawn {
            session: Shows::of(&snapshot),
            layer,
            layout,
            labels: labels.read(cx).revision(),
            scale,
            settings: editor.settings(cx),
            selected: editor.selected(),
            multi: editor.multi().map(|key| (key.row, key.col)).collect(),
            picking: editor.has_picked(),
            flash: editor.flash().cloned(),
            preview,
            tester: snapshot.matrix.tester.then(|| Arc::clone(&snapshot.matrix)),
            pack: (
                editor.pack_tab(),
                editor.pending_apply().is_some(),
                editor.applying(),
                editor.apply_failed(),
            ),
        };
        if self.drawn.as_ref() == Some(&drawn) {
            return;
        }
        self.drawn = Some(drawn);
        let (shown, kept) = preview.unwrap_or((layer, None));
        let title = cx.t("editor.keymap.title");
        // The Default tab is the keymap without the pack.
        let legends = pack.as_deref().filter(|_| editor.pack_tab() != Some(PackTab::Base));
        let mut props = layer_props(keyboard, shown, kept, legends, scale, title);
        // The inner rectangle of a tap/hold key starts no preview.
        props.options.hover_outer_part_only = true;
        let settings = editor.settings(cx);
        let prefs = settings.as_ref().map(|s| &s.prefs);
        props.wires = prefs
            .filter(|p| p.view_matrix_wires)
            .map(|p| Arc::new(effective_cells(p.view_matrix.as_ref(), &keyboard.layout.keys)));
        if let Some(selected) = editor.selected() {
            props.marks.selected = Some(drawn_slot(selected.slot));
            props.marks.selected_mask_part = selected.mask_part;
        }
        props.marks.multi_selected = Arc::new(editor.multi().map(Slot::Key).collect::<HashSet<_>>());
        props.marks.flash = editor.flash().cloned();
        let tester = snapshot.matrix.tester;
        if tester {
            let drawn = |keys: &BTreeSet<(u32, u32)>| {
                Arc::new(keys.iter().map(|&(row, col)| Slot::Key(MatrixPos::new(row, col))).collect())
            };
            props.marks.pressed = drawn(&snapshot.matrix.pressed);
            props.marks.ever_pressed = drawn(&snapshot.matrix.ever_pressed);
        }
        props.options.drag_swap = !editor.has_picked() && !tester;
        if editor.pack_read_only() {
            props.options.read_only = true;
            props.options.drag_swap = false;
            props.wires = None;
        }
        self.board.update(cx, |board, cx| board.set_props(props, window, cx));
        cx.notify();
    }

    fn event(&mut self, event: &KeyboardEvent, window: &mut Window, cx: &mut Context<Self>) {
        let editor = app_state(cx).editor.clone();
        // A simulation takes no edit, and shows no preview or bubble.
        if editor.read(cx).pack_read_only() {
            return;
        }
        match *event {
            KeyboardEvent::HoverStart { slot, bounds, .. } => {
                self.hover(Source::Key(slot), window, cx);
                self.hover_entry(slot, bounds, window, cx);
            }
            KeyboardEvent::HoverEnd => {
                self.end_preview(window, cx);
                self.hide_entry(cx);
            }
            // A press and a click act on the layer itself, so the preview goes
            // first.
            KeyboardEvent::Press { .. }
            | KeyboardEvent::Click { .. }
            | KeyboardEvent::DoubleClick { .. }
            | KeyboardEvent::AuxClick { .. }
            | KeyboardEvent::DragStart { .. } => {
                self.end_preview(window, cx);
                self.hide_entry(cx);
            }
            _ => {}
        }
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
            KeyboardEvent::DoubleClick { slot: drawn, part, bounds, .. } => {
                if let Some(slot) = session_slot(drawn) {
                    self.popup_anchor = Some((drawn, bounds));
                    editor.update(cx, |editor, cx| editor.open_popover(slot, part == Part::Inner, cx));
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
        let label = match self.preview() {
            Some(target) => {
                let name = layer_label(&names, usize::from(target.layer), cx);
                cx.t_args("editor.keymap.layerPreview", &Args::new().with("label", name.as_ref()))
            }
            None if editor.read(cx).pack_read_only() => {
                let name = layer_label(&names, usize::from(layer), cx);
                cx.t_args("editor.keymap.layerPreview", &Args::new().with("label", name.as_ref()))
            }
            None => layer_label(&names, usize::from(layer), cx),
        };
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
        let ring = self.layer_ring().filter(|_| !editor.read(cx).pack_read_only());
        let footer_extra = pack::apply_button(cx);
        let card = Card { id: "primary-pane", layer_label: label, label_color: None, selected, footer_extra }
            .render(&self.board, |event, _, cx| Self::deselect(event.modifiers(), cx), ring, window, cx);
        let toolbar = self.toolbar(&snapshot, cx);
        let menu_column = self.menu_column(cx);
        // Centred where there is room, and from the left end where there is
        // not, so that both ends can be scrolled to.
        let row = div().flex().flex_none().items_start().mx_auto().child(card).children(pack::pack_tabs(cx));
        let surface = sideways("keymap-surface".into(), &self.surface_scroll, row).flex_1();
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
            let style = StyleRefinement::default().flex_none().w(Fold::list_width(open)).h_full();
            let list = cached_view(&self.layer_panel, style, window).into_any_element();
            self.layer_fold.frame(open, list)
        });
        let picker =
            cached_view(&self.picker, StyleRefinement::default().flex_1().min_w_0().h_full(), window);
        // Not over the unlock dialog a write from it asked for.
        let popup = self.popup.as_ref().filter(|_| snapshot.unlock.is_none()).map(|popup| {
            // Out of the column's flow, so that it takes no room there.
            div().absolute().child(popup.view().clone())
        });
        let bottom = div().flex().flex_1().min_h_0().gap(space(2.)).children(layer_panel).child(picker);
        let pane = cx.entity();
        div()
            .on_prepaint(move |bounds, _, cx| {
                pane.update(cx, |this, cx| {
                    if this.pane_bottom != bounds.bottom() {
                        this.pane_bottom = bounds.bottom();
                        cx.notify();
                    }
                });
            })
            .size_full()
            .flex()
            .flex_col()
            .gap(space(3.))
            .child(top)
            .child(bottom)
            .children(self.menu_popover(window, cx))
            .children(popup)
            .children(pack::apply_dialog(cx))
            .children(self.dialog.as_ref().map(Dialog::element))
            .child(div().absolute().child(self.entry_bubble.clone()))
            .children(self.preview_dialog.as_ref().map(|(dialog, _)| dialog.clone()))
            .children(self.view_matrix.as_ref().map(|(dialog, _)| dialog.clone()))
    }
}
