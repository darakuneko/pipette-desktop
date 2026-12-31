// SPDX-License-Identifier: GPL-2.0-or-later
//! The rows of the macro editor, one for each action (MacroActionItem.tsx):
//! their inputs and keycode fields, and how they are drawn.

use gpui_kit::base::ElementExt as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Bounds, Context, ElementId, Entity, IntoElement, Pixels, Role, SharedString, Subscription,
    TestSupportExt as _, Window, div,
};
use pipette_keyboard_data::MacroAction;

use super::MacroDialog;
use crate::assets::IconName;
use crate::components::{Icon, IconButton, RemStyled as _, Tooltip, new_input_state};
use crate::editors::macros::session::{ActionKind, Place, read_delay};
use crate::i18n::Translate as _;
use crate::metrics::{ICON_SM, LINE_SM, LINE_XS, RADIUS, TEXT_SM, TEXT_XS, rem, space};
use crate::picker::masked::MaskPart;
use crate::picker::{FIELD_SIZE, FieldEvent, FieldProps, KeycodeField};
use crate::theme::{ActivePalette as _, color::with_alpha};

/// The views of one action.
pub(super) struct Row {
    kind: ActionKind,
    input: Option<(Entity<InputState>, Subscription)>,
    keys: Vec<(Entity<KeycodeField>, Subscription)>,
}

/// The action being dragged.
struct Dragged {
    action: usize,
    label: SharedString,
}

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        div()
            .px(space(3.))
            .py(space(1.5))
            .rounded(RADIUS)
            .border_rem(1.)
            .border_color(palette.accent)
            .bg(palette.surface_alt)
            .opacity(0.8)
            .text_size(TEXT_SM)
            .line_height(LINE_SM)
            .text_color(palette.content)
            .child(self.label.clone())
    }
}

/// The text of an input for an action.
fn input_text(action: &MacroAction) -> Option<String> {
    match action {
        MacroAction::Text(text) => Some(text.to_string_lossy().into_owned()),
        MacroAction::Delay(delay) => Some(format!("{delay}")),
        _ => None,
    }
}

impl MacroDialog {
    /// Brings the rows' inputs and fields in line with the actions.
    pub(super) fn sync_rows(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let actions = self.editor.actions().to_vec();
        self.rows.truncate(actions.len());
        for (at, action) in actions.iter().enumerate() {
            let kind = ActionKind::of(action);
            if self.rows.get(at).is_none_or(|row| row.kind != kind) {
                let row = self.new_row(at, kind, window, cx);
                if at < self.rows.len() {
                    self.rows[at] = row;
                } else {
                    self.rows.push(row);
                }
            }
            if let Some(text) = input_text(action)
                && let Some((input, _)) = &self.rows[at].input
                && input.read(cx).value() != text.as_str()
            {
                input.update(cx, |input, cx| input.set_value(text, window, cx));
            }
            self.sync_keys(at, action, window, cx);
        }
    }

    fn new_row(&mut self, at: usize, kind: ActionKind, window: &mut Window, cx: &mut Context<Self>) -> Row {
        let input = matches!(kind, ActionKind::Text | ActionKind::Delay).then(|| {
            let input = new_input_state(window, cx);
            let events =
                cx.subscribe_in(&input, window, move |this, input, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::Change) {
                        let typed = input.read(cx).value();
                        this.typed(at, &typed, window, cx);
                    }
                });
            (input, events)
        });
        Row { kind, input, keys: Vec::new() }
    }

    /// What was typed into the input of the action `at`.
    fn typed(&mut self, at: usize, typed: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(action) = self.editor.actions().get(at) else { return };
        match action {
            MacroAction::Text(text) if text.to_string_lossy() != typed => self.editor.set_text(at, typed),
            MacroAction::Delay(delay) => {
                let read = read_delay(typed);
                if read != *delay {
                    self.editor.set_delay(at, read);
                } else if typed == format!("{read}") {
                    return;
                }
            }
            _ => return,
        }
        self.after_change(window, cx);
    }

    fn sync_keys(&mut self, at: usize, action: &MacroAction, window: &mut Window, cx: &mut Context<Self>) {
        let keycodes = action.keycodes().unwrap_or_default().to_vec();
        self.rows[at].keys.truncate(keycodes.len());
        let kind = ActionKind::of(action);
        let selected = self.editor.selected();
        let editing = selected.is_some();
        let label = cx.t(kind.label_key());
        for (key, code) in keycodes.iter().enumerate() {
            let place = Place { action: at, key };
            let mut props = FieldProps::new(self.props.picker.table.clone(), *code, label.clone());
            props.selected = selected == Some(place);
            props.selected_mask_part = props.selected && self.editor.mask().part() == Some(MaskPart::Inner);
            props.mask_parts = editing;
            props.double_click = props.selected;
            props.delete = editing;
            props.tooltip = editing;
            props.disabled = self.recording.is_some() || self.editor.locked();
            if let Some((field, _)) = self.rows[at].keys.get(key) {
                field.update(cx, |field, cx| field.set_props(props, window, cx));
            } else {
                let id = ElementId::Name(format!("macro-key-{at}-{key}").into());
                let field = cx.new(|cx| KeycodeField::new(id, props, window, cx));
                let events = cx.subscribe_in(&field, window, move |this, _, event, window, cx| {
                    this.on_field(place, *event, window, cx);
                });
                self.rows[at].keys.push((field, events));
            }
        }
    }

    fn on_field(&mut self, place: Place, event: FieldEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.recording.is_some() {
            return;
        }
        match event {
            FieldEvent::Select => self.editor.press_key(place),
            FieldEvent::MaskPart(part) => self.editor.press_part(place, part),
            FieldEvent::DoubleClick { bounds } => {
                self.anchor = bounds;
                self.editor.open_popover(place);
            }
            FieldEvent::Delete => self.editor.delete_key(place),
        }
        self.after_change(window, cx);
    }

    /// The keycode field of a place.
    pub fn field(&self, place: Place) -> Option<&Entity<KeycodeField>> {
        self.rows.get(place.action).and_then(|row| row.keys.get(place.key)).map(|(field, _)| field)
    }

    /// The dashed place after the keycodes of an action.
    fn add_key(&self, at: usize, count: usize, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let selected = self.editor.selected() == Some(Place { action: at, key: count });
        let disabled = self.recording.is_some() || self.editor.locked();
        let label = cx.t("editor.macro.addKeycode");
        let accent = palette.accent;
        let id = ElementId::Name(format!("macro-add-key-{at}").into());
        let area = std::rc::Rc::new(std::cell::Cell::new(Bounds::<Pixels>::default()));
        let measure = area.clone();
        let button = div()
            .id(id.clone())
            .role(Role::Button)
            .aria_label(label.clone())
            .flex_shrink_0()
            .size(rem(FIELD_SIZE as f32))
            .rounded(RADIUS)
            .border_rem(1.)
            .border_dashed()
            .border_color(if selected { accent } else { palette.edge })
            .when(disabled, |this| this.opacity(0.5))
            .when(!disabled, |this| {
                this.cursor_pointer().tab_index(0).hover(move |style| style.border_color(accent)).on_click(
                    cx.listener(move |this, event: &gpui_kit::ClickEvent, window, cx| {
                        let place = Place { action: at, key: count };
                        this.editor.press_key(place);
                        // A second click on the place opens the popover.
                        if event.click_count() == 2 && this.editor.selected() == Some(place) {
                            this.anchor = area.get();
                            this.editor.open_popover(place);
                        }
                        this.after_change(window, cx);
                    }),
                )
            })
            .on_prepaint(move |bounds, _, _| measure.set(bounds))
            .test_support();
        let tip = ElementId::Name(format!("macro-add-key-tip-{at}").into());
        Tooltip::new(tip, label, button.into_any_element()).into_any_element()
    }

    fn keys(&self, at: usize, cx: &mut Context<Self>) -> gpui_kit::Div {
        let fields: Vec<_> = self
            .rows
            .get(at)
            .map_or_else(Vec::new, |row| row.keys.iter().map(|(field, _)| field.clone()).collect());
        let count = fields.len();
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .flex_wrap()
            .items_center()
            .gap(space(1.))
            .children(fields)
            .child(self.add_key(at, count, cx))
    }

    fn content(&self, at: usize, action: &MacroAction, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let disabled = self.recording.is_some() || self.editor.locked();
        let input = self.rows.get(at).and_then(|row| row.input.as_ref()).map(|(input, _)| input);
        let styled = |input: &Entity<InputState>, id: String, label: SharedString| {
            let element =
                Input::new(input).id(ElementId::Name(id.into())).aria_label(label).disabled(disabled);
            gpui_kit::Styled::h(element, rem(30.))
                .px(space(2.))
                .py(space(1.))
                .rounded(RADIUS)
                .border_rem(1.)
                .bg(palette.surface)
                .text_size(TEXT_SM)
                .line_height(LINE_SM)
                .text_color(palette.content)
        };
        match (action, input) {
            (MacroAction::Text(text), Some(input)) => {
                let valid = pipette_keyboard_data::macros::is_valid_macro_text(text);
                let element = styled(input, format!("macro-text-{at}"), cx.t("editor.macro.text"))
                    .when(!valid, |this| this.border_color(palette.danger));
                let message = (!valid).then(|| {
                    div()
                        .mt(space(0.5))
                        .text_size(TEXT_XS)
                        .line_height(LINE_XS)
                        .text_color(palette.danger)
                        .child(cx.t("editor.macro.asciiOnly"))
                });
                div().flex_1().min_w_0().child(element).children(message).into_any_element()
            }
            (MacroAction::Delay(_), Some(input)) => div()
                .flex()
                .flex_1()
                .items_center()
                .gap(space(1.))
                .child(div().w(space(24.)).child(styled(
                    input,
                    format!("macro-delay-{at}"),
                    cx.t("editor.macro.delay"),
                )))
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .line_height(LINE_SM)
                        .text_color(palette.content_secondary)
                        .child("ms"),
                )
                .into_any_element(),
            _ => self.keys(at, cx).into_any_element(),
        }
    }

    /// The row of the action `at` in the list.
    fn row(&self, at: usize, action: &MacroAction, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let disabled = self.recording.is_some() || self.editor.locked();
        let label = cx.t(ActionKind::of(action).label_key());
        let dragged_label = label.clone();
        let this = cx.entity().downgrade();
        let handle = div()
            .id(ElementId::Name(format!("macro-drag-{at}").into()))
            .test_support()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(space(1.5))
            .border_r(rem(1.))
            .border_color(palette.edge)
            .py(space(1.))
            .pl(space(1.))
            .pr(space(3.))
            .child(Icon::new(IconName::GripVertical).size(ICON_SM).color(palette.content_muted))
            .child(
                div()
                    .min_w(space(9.))
                    .text_center()
                    .text_size(TEXT_SM)
                    .line_height(LINE_SM)
                    .text_color(palette.content_secondary)
                    .child(label),
            )
            .when(!disabled, |this| {
                this.cursor_grab().on_drag(
                    Dragged { action: at, label: dragged_label },
                    |dragged, _, _, cx| {
                        let (action, label) = (dragged.action, dragged.label.clone());
                        cx.new(|_| Dragged { action, label })
                    },
                )
            });
        let delete_label = cx.t("common.delete");
        let delete = IconButton::new(
            ElementId::Name(format!("macro-delete-{at}").into()),
            IconName::X,
            delete_label.clone(),
        )
        .disabled(disabled)
        .on_click(move |_, window, cx| {
            this.update(cx, |this, cx| {
                this.editor.delete_action(at);
                this.after_change(window, cx);
            })
            .ok();
        });
        let accent = palette.accent;
        div()
            .id(ElementId::Name(format!("macro-row-{at}").into()))
            .test_support()
            .flex()
            .items_center()
            .gap(space(2.))
            .rounded(RADIUS)
            .border_rem(1.)
            .border_color(palette.edge)
            .bg(palette.surface_alt)
            .px(space(2.))
            .py(space(1.5))
            .when(!disabled, |row| {
                row.drag_over::<Dragged>(move |style, dragged, _, _| {
                    // A line on the side the dragged action would come to.
                    if dragged.action == at {
                        style
                    } else {
                        style.border_color(accent).bg(with_alpha(accent, 0.05))
                    }
                })
                .on_drop(cx.listener(move |this, dragged: &Dragged, window, cx| {
                    this.editor.move_action(dragged.action, at);
                    this.after_change(window, cx);
                }))
            })
            .child(handle)
            .child(self.content(at, action, cx))
            .child(Tooltip::new(
                ElementId::Name(format!("macro-delete-tip-{at}").into()),
                delete_label,
                delete.into_any_element(),
            ))
            .into_any_element()
    }

    /// The one row shown while a keycode of the action `at` is picked.
    fn picked_row(&self, at: usize, action: &MacroAction, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let this = cx.entity().downgrade();
        let close = IconButton::new("macro-close-edit", IconName::X, cx.t("common.close"))
            .size(crate::metrics::ICON_LG)
            .disabled(self.recording.is_some())
            .on_click(move |_, window, cx| {
                this.update(cx, |this, cx| {
                    this.editor.revert_edit();
                    this.after_change(window, cx);
                })
                .ok();
            });
        div()
            .id(ElementId::Name(format!("macro-row-{at}").into()))
            .test_support()
            .flex()
            .items_center()
            .gap(space(3.))
            .child(
                div()
                    .min_w(space(15.))
                    .text_size(TEXT_SM)
                    .line_height(LINE_SM)
                    .text_color(palette.content)
                    .child(cx.t(ActionKind::of(action).label_key())),
            )
            .child(self.keys(at, cx))
            .child(div().ml_auto().child(close))
            .into_any_element()
    }

    pub(super) fn action_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let editing = self.editor.selected().map(|place| place.action);
        let actions = self.editor.actions().to_vec();
        actions
            .iter()
            .enumerate()
            .filter(|(at, _)| editing.is_none_or(|editing| editing == *at))
            .map(
                |(at, action)| {
                    if editing.is_some() { self.picked_row(at, action, cx) } else { self.row(at, action, cx) }
                },
            )
            .collect()
    }
}
