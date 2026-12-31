// SPDX-License-Identifier: GPL-2.0-or-later
//! The View Matrix editor (ViewMatrixModal.tsx, ViewMatrixPanel.tsx): the
//! keymap with each key's row and column in the View Matrix, keys selected by
//! clicks, and below it View Wires, the Row and Col lists and Reset. Every
//! change is saved as it is made.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use gpui_kit::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription,
    TestSupportExt as _, Window, div,
};
use pipette_js_json::Value;
use pipette_layout::MatrixPos;
use pipette_session::{KeyboardSettings, Snapshot};

use super::board::layer_props;
use super::zoom_field::ScaleField;
use crate::assets::IconName;
use crate::components::{
    Button, ButtonVariant, Card, ConfirmAction, IconButton, Modal, ModalHeader, ModalHeight, RemStyled as _,
    Select, SelectKind, SelectOption,
};
use crate::i18n::Translate as _;
use crate::keyboard::{Fill, KeyLegend, KeyboardEvent, KeyboardProps, KeyboardView, Slot};
use crate::metrics::{ICON_SM, LINE_XS, TEXT_XS, rem, space};
use crate::state::view_matrix::{Axis, effective_cell, effective_cells, with_axis};
use crate::state::{MAX_SCALE, MIN_SCALE, app_state, walk_keys};
use crate::theme::ActivePalette as _;

/// Wider than any window, so the dialog takes the most it may.
const WIDTH: f32 = 4000.;
const HEIGHT: f32 = 0.9;
/// `max-w-prose` of the notice.
const NOTICE_WIDTH: f32 = 460.;

/// The dialog asks to be closed.
pub(super) struct Closed;

pub(super) struct ViewMatrixDialog {
    board: Entity<KeyboardView>,
    scale: Entity<ScaleField>,
    selected: BTreeSet<(u32, u32)>,
    /// The key a Shift click ranges from.
    anchor: Option<MatrixPos>,
    reset: ConfirmAction,
    close_focus: FocusHandle,
    _subscriptions: [Subscription; 4],
}

impl EventEmitter<Closed> for ViewMatrixDialog {}

/// The keyboard's saved map and whether the wires are drawn.
fn saved(settings: Option<&KeyboardSettings>) -> (Option<&Value>, bool) {
    let prefs = settings.map(|s| &s.prefs);
    (prefs.and_then(|p| p.view_matrix.as_ref()), prefs.is_some_and(|p| p.view_matrix_wires))
}

fn open_settings(cx: &gpui_kit::App) -> Option<Arc<KeyboardSettings>> {
    app_state(cx).editor.read(cx).settings(cx)
}

fn save(key: &'static str, value: Value, cx: &mut gpui_kit::App) {
    let editor = app_state(cx).editor.clone();
    editor.update(cx, |editor, cx| editor.save_setting(key, value, cx));
}

impl ViewMatrixDialog {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let board =
            cx.new(|cx| KeyboardView::new("view-matrix-keyboard", KeyboardProps::default(), window, cx));
        let scale = cx.new(|cx| ScaleField::new("view-matrix-scale", "view-matrix-scale-input", cx));
        let state = app_state(cx);
        let (session, editor, labels) = (state.session.clone(), state.editor.clone(), state.labels.clone());
        let subscriptions = [
            cx.observe_in(&session, window, |this, _, window, cx| this.follow(window, cx)),
            cx.observe_in(&editor, window, |this, _, window, cx| this.follow(window, cx)),
            cx.observe_in(&labels, window, |this, _, window, cx| this.follow(window, cx)),
            cx.subscribe_in(&board, window, |this, _, event: &KeyboardEvent, window, cx| {
                this.event(event, window, cx);
            }),
        ];
        let mut this = Self {
            board,
            scale,
            selected: BTreeSet::new(),
            anchor: None,
            reset: ConfirmAction::default(),
            close_focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        };
        this.follow(window, cx);
        this
    }

    /// The keymap drawing, for tests and tools.
    pub(super) fn board(&self) -> &Entity<KeyboardView> {
        &self.board
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = app_state(cx);
        let (editor, labels) = (state.editor.clone(), state.labels.clone());
        let snapshot = Arc::clone(state.session.read(cx).snapshot());
        // The unlock dialog must be seen, and a keyboard that is gone has no
        // matrix.
        let Some(keyboard) = snapshot.keyboard.as_ref().filter(|_| snapshot.unlock.is_none()) else {
            cx.emit(Closed);
            return;
        };
        let layout = snapshot.settings.as_ref().map_or_else(
            || editor.read(cx).local_layout().to_owned(),
            |s| s.prefs.keyboard_layout.to_string_lossy().into_owned(),
        );
        let pack = labels.update(cx, |labels, _| labels.pack(&layout));
        let editor = editor.read(cx);
        let scale = editor.keymap_scale(cx);
        let settings = editor.settings(cx);
        let (view_matrix, wires) = saved(settings.as_deref());
        let cells = effective_cells(view_matrix, &keyboard.layout.keys);
        let title = cx.t("editor.viewMatrix.label");
        let mut props = layer_props(keyboard, editor.layer(), None, pack.as_deref(), scale, title);
        let mut places: HashMap<MatrixPos, u32> = HashMap::new();
        for cell in cells.values() {
            *places.entry(*cell).or_default() += 1;
        }
        let mut legends = (*props.legends).clone();
        let mut fills = HashMap::new();
        for (&pos, &cell) in &cells {
            let slot = Slot::Key(pos);
            legends.insert(slot, KeyLegend::plain(format!("R {}\nC {}", cell.row, cell.col)));
            // Keys on one place have no order between them.
            if places.get(&cell).is_some_and(|&count| count > 1) {
                fills.insert(slot, Fill::Duplicate);
            }
        }
        props.legends = Arc::new(legends);
        props.marks.fills = Arc::new(fills);
        props.marks.multi_selected =
            Arc::new(self.selected.iter().map(|&(r, c)| Slot::Key(MatrixPos::new(r, c))).collect());
        props.wires = wires.then(|| Arc::new(cells));
        self.board.update(cx, |board, cx| board.set_props(props, window, cx));
        cx.notify();
    }

    fn event(&mut self, event: &KeyboardEvent, window: &mut Window, cx: &mut Context<Self>) {
        match *event {
            KeyboardEvent::Click { slot: Slot::Key(pos), modifiers, .. } => {
                let key = (pos.row, pos.col);
                if modifiers.ctrl {
                    if !self.selected.remove(&key) {
                        self.selected.insert(key);
                    }
                    self.anchor = Some(pos);
                } else if modifiers.shift {
                    self.extend(pos, cx);
                } else {
                    self.selected = BTreeSet::from([key]);
                    self.anchor = Some(pos);
                }
            }
            KeyboardEvent::BackgroundClick { modifiers } if !modifiers.ctrl && !modifiers.shift => {
                self.clear();
            }
            _ => return,
        }
        self.follow(window, cx);
    }

    fn clear(&mut self) {
        self.selected.clear();
        self.anchor = None;
    }

    /// Adds the keys from the anchor to `pos`, in the order the layout names
    /// them: the order being edited would move under the range.
    fn extend(&mut self, pos: MatrixPos, cx: &Context<Self>) {
        let keyboard = app_state(cx).session.read(cx).snapshot().keyboard.clone();
        // Without a View Matrix the walk is by matrix place; the layout's own
        // order is wanted here.
        let order: Vec<MatrixPos> = keyboard.map_or_else(Vec::new, |keyboard| {
            let walked: BTreeSet<_> =
                walk_keys(&keyboard, None).into_iter().map(|p| (p.row, p.col)).collect();
            keyboard
                .layout
                .keys
                .iter()
                .filter(|key| !key.decal)
                .filter_map(|key| key.matrix_pos())
                .filter(|p| walked.contains(&(p.row, p.col)))
                .collect()
        });
        let index = |key| order.iter().position(|&k| k == key);
        match (self.anchor.and_then(index), index(pos)) {
            (Some(a), Some(b)) => {
                self.selected.extend(order[a.min(b)..=a.max(b)].iter().map(|p| (p.row, p.col)));
            }
            _ => {
                self.selected = BTreeSet::from([(pos.row, pos.col)]);
                self.anchor = Some(pos);
            }
        }
    }

    fn set_axis(&mut self, axis: Axis, value: u32, cx: &mut Context<Self>) {
        let selection: Vec<MatrixPos> = self.selected.iter().map(|&(r, c)| MatrixPos::new(r, c)).collect();
        if selection.is_empty() {
            return;
        }
        let settings = open_settings(cx);
        let (view_matrix, _) = saved(settings.as_deref());
        save("viewMatrix", with_axis(view_matrix, &selection, axis, value), cx);
    }

    fn axis_list(&self, axis: Axis, snapshot: &Snapshot, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (id, key): (&'static str, &str) = match axis {
            Axis::Row => ("view-matrix-row-select", "editor.viewMatrix.rowLabel"),
            Axis::Col => ("view-matrix-col-select", "editor.viewMatrix.colLabel"),
        };
        let label = cx.t(key);
        let count = snapshot.keyboard.as_ref().map_or(0, |k| k.rows().max(k.cols()));
        let options: Vec<SelectOption> =
            (0..count).map(|i| SelectOption::new(i.to_string(), i.to_string())).collect();
        // One selected key shows its place; several may differ.
        let single = (self.selected.len() == 1).then(|| self.selected.first().copied()).flatten();
        let settings = open_settings(cx);
        let value = single.map(|(row, col)| {
            let cell = effective_cell(saved(settings.as_deref()).0, MatrixPos::new(row, col));
            match axis {
                Axis::Row => cell.row,
                Axis::Col => cell.col,
            }
        });
        let this = cx.entity().downgrade();
        let text: SharedString = value.map(|v| v.to_string()).unwrap_or_default().into();
        let mut select = Select::new(id, label.clone(), options, text)
            .kind(SelectKind::Footer)
            .disabled(self.selected.is_empty())
            .on_change(move |chosen, _, cx| {
                if let Ok(value) = chosen.parse() {
                    this.update(cx, |this, cx| this.set_axis(axis, value, cx)).ok();
                }
            });
        if value.is_none() {
            select = select.trigger_name(cx.t("editor.viewMatrix.blankOption"));
        }
        div()
            .flex()
            .items_center()
            .gap(space(2.))
            .text_size(TEXT_XS)
            .line_height(LINE_XS)
            .text_color(cx.palette().content_secondary)
            .child(label)
            .child(select)
    }

    fn footer(&self, snapshot: &Snapshot, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let settings = open_settings(cx);
        let (_, wires) = saved(settings.as_deref());
        let toggle = Button::new("view-matrix-wires-toggle", cx.t("editor.viewMatrix.wires"))
            .variant(if wires { ButtonVariant::AccentOutlineXs } else { ButtonVariant::OutlineXs })
            .pressed(wires)
            .on_click(move |_, _, cx| save("viewMatrixWires", Value::Bool(!wires), cx));
        let rows = self.axis_list(Axis::Row, snapshot, cx);
        let cols = self.axis_list(Axis::Col, snapshot, cx);
        let reset = if self.reset.confirming {
            div()
                .flex()
                .items_center()
                .gap(space(2.))
                .child(
                    Button::new("view-matrix-reset-confirm-button", cx.t("common.confirmReset"))
                        .variant(ButtonVariant::DangerOutline)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.reset.reset();
                            // Reset removes the field, which tells it apart from
                            // the last entry taken back.
                            save("viewMatrix", Value::Null, cx);
                            cx.notify();
                        })),
                )
                .child(Button::new("view-matrix-reset-cancel-button", cx.t("common.cancel")).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.reset.reset();
                        cx.notify();
                    }),
                ))
                .into_any_element()
        } else {
            Button::new("view-matrix-reset-button", cx.t("common.reset"))
                .on_click(cx.listener(|this, _, _, cx| {
                    let _ = this.reset.trigger();
                    cx.notify();
                }))
                .into_any_element()
        };
        div()
            .flex()
            .flex_shrink_0()
            .flex_wrap()
            .items_center()
            .gap(space(4.))
            .px(space(5.))
            .py(space(3.))
            .border_top_rem(1.)
            .border_color(cx.palette().edge)
            .child(toggle)
            .child(rows)
            .child(cols)
            .child(div().ml_auto().child(reset))
    }

    fn zoom_row(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let scale = app_state(cx).editor.read(cx).keymap_scale(cx);
        let zoom = |id: &'static str, icon: IconName, key: &str, by: f64, disabled: bool| {
            IconButton::new(id, icon, cx.t(key)).size(ICON_SM).disabled(disabled).on_click(move |_, _, cx| {
                let editor = app_state(cx).editor.clone();
                editor.update(cx, |editor, cx| {
                    let scale = editor.keymap_scale(cx);
                    editor.set_keymap_scale(scale + by, cx);
                });
            })
        };
        let out = zoom(
            "view-matrix-zoom-out",
            IconName::ZoomOut,
            "editor.keymap.zoomOut",
            -0.1,
            scale <= MIN_SCALE,
        );
        let inward =
            zoom("view-matrix-zoom-in", IconName::ZoomIn, "editor.keymap.zoomIn", 0.1, scale >= MAX_SCALE);
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(space(1.))
            .child(
                div().flex().items_center().gap(space(1.)).child(out).child(self.scale.clone()).child(inward),
            )
            .child(
                div()
                    .id("view-matrix-notice")
                    .test_support()
                    .max_w(rem(NOTICE_WIDTH))
                    .text_center()
                    .text_size(TEXT_XS)
                    .line_height(LINE_XS)
                    .text_color(cx.palette().content_muted)
                    .child(cx.t("editor.viewMatrix.notice")),
            )
    }
}

impl Render for ViewMatrixDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let snapshot = Arc::clone(app_state(cx).session.read(cx).snapshot());
        let title = cx.t("editor.viewMatrix.label");
        let this = cx.entity().downgrade();
        let dismiss = this.clone();
        let header = ModalHeader::new(title.clone(), "view-matrix-close", move |_, cx| {
            this.update(cx, |_, cx| cx.emit(Closed)).ok();
        })
        .close_focus(&self.close_focus);
        // `px-5 pt-4 pb-3 border-b`.
        let header = div()
            .flex_shrink_0()
            .pb(space(3.))
            .border_bottom_rem(1.)
            .border_color(cx.palette().edge)
            .child(header);
        let clear = cx.entity().downgrade();
        let card = Card {
            id: "view-matrix-pane",
            layer_label: "".into(),
            label_color: None,
            selected: None,
            footer_extra: None,
        }
        .render(
            &self.board,
            move |_, window, cx| {
                clear
                    .update(cx, |this, cx| {
                        this.clear();
                        this.follow(window, cx);
                    })
                    .ok();
            },
            None,
            window,
            cx,
        );
        let zoom = self.zoom_row(cx);
        let body = div()
            .id("view-matrix-body")
            .flex()
            .flex_1()
            .min_h_0()
            .overflow_scroll()
            .px(space(5.))
            .py(space(4.))
            .child(div().m_auto().flex().flex_col().items_center().gap(space(2.)).child(card).child(zoom));
        let footer = self.footer(&snapshot, cx);
        Modal::new("view-matrix-modal", title)
            .width(rem(WIDTH))
            .height(ModalHeight::Fraction(HEIGHT))
            .ignore_backdrop()
            .initial_focus(&self.close_focus)
            .on_close(move |_, cx| {
                dismiss.update(cx, |_, cx| cx.emit(Closed)).ok();
            })
            .h_full()
            .child(header)
            .child(body)
            .child(footer)
    }
}
