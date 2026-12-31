// SPDX-License-Identifier: GPL-2.0-or-later
//! A select-only combobox: the form select (`SELECT` in the design rules),
//! the footer's UpwardSelect.tsx and the taller one of the Menu panel's
//! layout options.
//!
//! Focus stays on the trigger, which shows it by its accent border. Closed,
//! Down / Up / Enter / Space open the list on the current value, Home / End
//! on the first / last option. Open, the arrows move, Home / End jump, Enter /
//! Space pick and close, Escape and Tab close. Held Enter / Space do nothing,
//! losing focus closes the list, and a press outside it closes it and does
//! nothing else.

use std::rc::Rc;

use gpui_kit::base::A11yDisabledExt as _;
use gpui_kit::{
    App, ClickEvent, Context, ElementId, Entity, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, RenderOnce, Role, ScrollStrategy, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, TestSupportExt as _, UniformListScrollHandle, Window, div, prelude::*,
};

use super::floating::Floating;
use super::layers::{self, LayerKind};
use super::select_listbox;
use super::{Icon, RemStyled as _, SelectOption, SelectOptions, child_id, keyed_focus};
use crate::assets::IconName;
use crate::metrics::{ICON_XS, LINE_SM, LINE_XS, RADIUS, TEXT_SM, TEXT_XS, rem, space, to_pixels};
use crate::theme::{ActivePalette as _, color::with_alpha};

/// The key context of the form select: like a native `<select>`, a focused
/// one keeps Escape from closing the modal around it.
pub(crate) const FORM_SELECT_CONTEXT: &str = "FormSelect";

/// Which of the app's two selects it is: the look and the keys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SelectKind {
    /// A native-like `<select>`: as wide as its widest option, the arrows and
    /// Escape are its own.
    #[default]
    Form,
    /// `UpwardSelect`: the small one of the footer.
    Footer,
    /// A form select as the web view draws it with the padding of
    /// LayoutOptionsPanel.tsx.
    Panel,
}

/// Which side of the trigger the list opens on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListSide {
    /// The side with more room.
    Auto,
    Above,
    Below,
}

pub(crate) type ChangeHandler = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Select {
    id: ElementId,
    label: SharedString,
    options: SelectOptions,
    value: SharedString,
    kind: SelectKind,
    side: Option<ListSide>,
    trigger_name: Option<SharedString>,
    disabled: bool,
    description: Option<SharedString>,
    sizer: Option<SelectOptions>,
    on_change: Option<ChangeHandler>,
}

impl Select {
    /// `value` is the id of the chosen option.
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        options: impl Into<SelectOptions>,
        value: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            options: options.into(),
            value: value.into(),
            kind: SelectKind::default(),
            side: None,
            trigger_name: None,
            disabled: false,
            description: None,
            sizer: None,
            on_change: None,
        }
    }

    pub fn kind(mut self, kind: SelectKind) -> Self {
        self.kind = kind;
        self
    }

    /// The side the list opens on; by default the side with more room for a
    /// form select, above for a footer one.
    pub fn opens(mut self, side: ListSide) -> Self {
        self.side = Some(side);
        self
    }

    /// The closed trigger's text, when it differs from the option's name.
    pub fn trigger_name(mut self, name: impl Into<SharedString>) -> Self {
        self.trigger_name = Some(name.into());
        self
    }

    /// Makes a form or panel select as wide as the widest of `options`, so
    /// that the selects of a group line up.
    pub fn sized_by(mut self, options: impl Into<SelectOptions>) -> Self {
        self.sizer = Some(options.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn on_change(mut self, handler: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

pub(crate) struct State {
    pub(crate) open: bool,
    pub(crate) active: usize,
    pub(crate) scroll: UniformListScrollHandle,
    _tab: Subscription,
}

impl State {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let window_id = window.window_handle().window_id();
        // Tab is bound above the trigger, and may leave the focus where it is.
        let tab = cx.observe_keystrokes(move |this, event, window, cx| {
            if event.keystroke.key == "tab" && window.window_handle().window_id() == window_id {
                this.close(cx);
            }
        });
        Self { open: false, active: 0, scroll: UniformListScrollHandle::new(), _tab: tab }
    }

    /// Opens or moves to `index` and brings that option into view.
    pub(crate) fn move_to(&mut self, index: usize, cx: &mut Context<Self>) {
        self.open = true;
        self.active = index;
        self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
        cx.notify();
    }

    pub(crate) fn close(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.open) {
            cx.notify();
        }
    }
}

/// The place of an open list among what floats over the window.
struct OpenList;

impl RenderOnce for Select {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.palette();
        let focus = keyed_focus(&self.id, window, cx);
        let state = window.use_keyed_state(self.id.clone(), cx, State::new);
        let disabled = self.disabled;
        let focused = focus.is_focused(window);
        // The list closes with its trigger's focus, and on a disabled trigger.
        if state.read(cx).open && (disabled || !focused) {
            state.update(cx, |state, _| state.open = false);
        }
        let open = state.read(cx).open;
        let footer = self.kind == SelectKind::Footer;
        let panel = self.kind == SelectKind::Panel;
        let selected = self.options.iter().position(|option| option.id == self.value);
        let current: SharedString = self
            .trigger_name
            .clone()
            .or_else(|| selected.and_then(|ix| self.options.get(ix)).map(|option| option.name.clone()))
            .unwrap_or_else(|| self.value.clone());

        let text = if footer {
            div().flex_1().min_w_0().truncate().child(current.clone())
        } else {
            // As wide as the longest option, as a native select is, and
            // narrower where there is no room.
            let size = to_pixels(14., window);
            let width = self.sizer.as_ref().unwrap_or(&self.options).widths(size, window, cx).name;
            div().w(width).min_w_0().truncate().child(current.clone())
        };
        let arrow = Icon::new(if footer { IconName::ChevronUp } else { IconName::ChevronDown })
            .size(ICON_XS)
            .color(if footer && !open {
                with_alpha(palette.content_secondary, 0.5)
            } else {
                palette.content_secondary
            });
        // The list floats outside the trigger, so the option the keys are on
        // is announced by a node of the trigger's own.
        let active = open
            .then(|| state.read(cx).active.min(self.options.len().saturating_sub(1)))
            .and_then(|index| self.options.get(index))
            .map(|option| {
                div()
                    .id(child_id(&self.id, "active"))
                    .test_support()
                    .role(Role::ListBoxOption)
                    .aria_label(option.name.clone())
                    .aria_selected(option.id == self.value)
                    .aria_active_descendant()
                    .absolute()
                    .size_0()
            });

        let toggle = state.clone();
        let toggle_focus = focus.clone();
        let start = selected.unwrap_or(0);
        let keys = state.clone();
        let key_options = self.options.clone();
        let on_change = self.on_change.clone();

        let trigger = div()
            .id(self.id.clone())
            .test_support()
            .role(Role::ComboBox)
            .aria_label(self.label.clone())
            .aria_expanded(open)
            .aria_value(current)
            .when_some(self.description, |this, text| this.aria_description(text))
            .relative()
            .flex()
            .min_w_0()
            .items_center()
            .border_rem(1.)
            .border_color(palette.edge)
            .rounded(RADIUS)
            .map(|this| {
                if footer {
                    this.min_w(space(16.))
                        .gap(space(1.))
                        .px(space(1.5))
                        .py(space(0.5))
                        .bg(palette.surface_alt)
                        .text_size(TEXT_XS)
                        .line_height(LINE_XS)
                        .text_color(palette.content_secondary)
                        .when(!disabled, |this| this.hover(|style| style.text_color(palette.content)))
                } else if panel {
                    this.h(rem(43.))
                        .gap(space(3.))
                        .pl(space(3.75))
                        .pr(space(2.))
                        .bg(palette.surface)
                        .text_size(TEXT_SM)
                        .line_height(LINE_SM)
                        .text_color(palette.content)
                        .key_context(FORM_SELECT_CONTEXT)
                } else {
                    // The arrow stays at the end of a stretched select.
                    this.justify_between()
                        .gap(space(2.))
                        .px(space(2.))
                        .py(space(1.))
                        .bg(palette.surface)
                        .text_size(TEXT_SM)
                        .line_height(LINE_SM)
                        .text_color(palette.content)
                        .key_context(FORM_SELECT_CONTEXT)
                }
            })
            .when(focused, |this| this.border_color(palette.accent))
            // Kept while focused and disabled, so that Tab goes on from here.
            .when(!disabled || focused, |this| {
                this.track_focus(&focus.clone().tab_index(0).tab_stop(!disabled))
            })
            .when(disabled, |this| this.opacity(0.5))
            .when(!disabled, |this| {
                this.cursor_pointer()
                    .on_click(move |event, window, cx| {
                        // Enter and Space are read on key down.
                        if matches!(event, ClickEvent::Keyboard(_)) {
                            return;
                        }
                        window.focus(&toggle_focus, cx);
                        toggle.update(cx, |state, cx| {
                            if state.open {
                                state.close(cx);
                            } else {
                                state.move_to(start, cx);
                            }
                        });
                    })
                    .on_key_down(move |event, window, cx| {
                        let keys = Keys {
                            state: &keys,
                            options: &key_options,
                            start,
                            on_change: on_change.as_ref(),
                            form: !footer,
                        };
                        keys.press(event, window, cx);
                    })
            })
            .child(text)
            .child(arrow)
            .children(active)
            .a11y_disabled(disabled);

        let floating = Floating::new(trigger);
        if !open {
            return floating;
        }
        let layer = window.use_keyed_state(child_id(&self.id, "layer"), cx, |window, cx| {
            layers::push(LayerKind::List, None, window, cx, |_, _, _, _, _| {});
            OpenList
        });
        let priority = layers::priority(layer.entity_id(), window, cx);
        select_listbox::attach(
            floating,
            select_listbox::List {
                id: self.id,
                label: self.label,
                options: self.options,
                value: self.value,
                footer,
                side: self.side.unwrap_or(if footer { ListSide::Above } else { ListSide::Auto }),
                layer: layer.entity_id(),
                state,
                on_change: self.on_change,
            },
            priority,
        )
    }
}

/// What a key press on the trigger works on.
struct Keys<'a> {
    state: &'a Entity<State>,
    options: &'a SelectOptions,
    start: usize,
    on_change: Option<&'a ChangeHandler>,
    form: bool,
}

impl Keys<'_> {
    fn press(&self, event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
        let key = event.keystroke.key.as_str();
        let (open, active) = {
            let state = self.state.read(cx);
            (state.open, state.active)
        };
        let last = self.options.len().saturating_sub(1);
        let active = active.min(last);
        if key == "escape" {
            // An open list owns Escape.
            if open {
                window.prevent_default();
                cx.stop_propagation();
                self.state.update(cx, State::close);
            }
            return;
        }
        let modified = event.keystroke.modifiers.modified();
        if modified || !matches!(key, "down" | "up" | "home" | "end" | "enter" | "space") {
            return;
        }
        window.prevent_default();
        // A form select keeps the arrows from scrolling what is around it.
        if self.form {
            cx.stop_propagation();
        }
        let activates = matches!(key, "enter" | "space");
        if event.is_held && activates {
            return;
        }
        let index = if !open {
            match key {
                "home" => 0,
                "end" => last,
                _ => self.start,
            }
        } else if activates {
            pick(self.state, self.options.get(active), self.on_change, window, cx);
            return;
        } else {
            match key {
                "down" => (active + 1).min(last),
                "up" => active.saturating_sub(1),
                "home" => 0,
                _ => last,
            }
        };
        self.state.update(cx, |state, cx| state.move_to(index, cx));
    }
}

/// Chooses `option` and closes the list.
pub(crate) fn pick(
    state: &Entity<State>,
    option: Option<&SelectOption>,
    on_change: Option<&ChangeHandler>,
    window: &mut Window,
    cx: &mut App,
) {
    state.update(cx, State::close);
    if let (Some(option), Some(on_change)) = (option, on_change) {
        on_change(&option.id, window, cx);
    }
}
