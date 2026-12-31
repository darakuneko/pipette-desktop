// SPDX-License-Identifier: GPL-2.0-or-later
//! The modal shell: a dimmed backdrop with a panel over the window.
//!
//! The open modals of a window form a stack in the order they opened. Each is
//! drawn above the ones before it, and only the last one takes Escape and
//! takes the focus back when it is lost. Focus moves into a modal when it
//! opens, Tab stays inside, and focus goes back where it was when it closes;
//! a modal that replaces another one inherits where that one would have gone
//! back to.
//!
//! Escape closes the modal unless a text input or a form select has the
//! focus, so that a press cannot discard work, and never while an IME is
//! composing. A click on the backdrop closes it unless the caller says
//! otherwise. Key presses do not reach what is under the modal; actions bound
//! above it still do, so a screen's shortcuts check [`super::modal_open`].
//! The one exception: a key that types into an input of the modal travels on,
//! its default prevented, since GPUI inserts the text only for a key nothing
//! consumed.
//!
//! The caller draws the modal while it is open and stops drawing it to close:
//! whether it is open is the caller's state. A modal taller than its room
//! scrolls; give it a [`super::ModalBody`] to keep a header and footer in
//! place.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::base::FocusTrapElement as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::input::{AnyInputState, Escape};
use gpui_kit::{
    AnyElement, App, Context, ElementId, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseButton, ParentElement, Refineable as _, Rems, RenderOnce, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, StyleRefinement, Styled, TestSupportExt as _, WeakFocusHandle, Window,
    anchored, div, prelude::*, relative,
};

use super::cached::layered;
use super::layers::{self, Layer, LayerKind};
use super::scroll::scroll_area;
use super::select::FORM_SELECT_CONTEXT;
use super::surface::surface_text;
use super::{RemStyled as _, child_id};
use crate::metrics::{Elevation, MODAL_MD, RADIUS_2XL, RADIUS_LG, TEXT_BASE, backdrop};
use crate::theme::ActivePalette as _;

/// The most of the window a modal takes that is as high as its content.
const CONTENT_MAX_HEIGHT: f32 = 0.9;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum ModalHeight {
    /// As high as its content.
    #[default]
    Content,
    /// This fraction of the window's height (`h-modal-80vh`).
    Fraction(f32),
    /// This height, or the fraction of the window when that is less
    /// (`h-modal-settings`).
    AtMost(Rems, f32),
}

type CloseHandler = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Modal {
    id: ElementId,
    label: SharedString,
    width: Rems,
    wide: bool,
    height: ModalHeight,
    backdrop_closes: bool,
    escape_from_input: bool,
    plain: bool,
    initial_focus: Option<FocusHandle>,
    on_close: Option<CloseHandler>,
    style: StyleRefinement,
    children: Vec<AnyElement>,
}

impl Modal {
    /// `id` names the panel, the backdrop is its `backdrop` part
    /// ([`super::child_id`]); `label` is the dialog's accessible name, usually
    /// its title.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            width: MODAL_MD,
            wide: false,
            height: ModalHeight::default(),
            backdrop_closes: true,
            escape_from_input: false,
            plain: false,
            initial_focus: None,
            on_close: None,
            style: StyleRefinement::default(),
            children: Vec::new(),
        }
    }

    /// One of the `MODAL_*` widths.
    pub fn width(mut self, width: Rems) -> Self {
        self.width = width;
        self
    }

    /// Up to 95% of the window's width instead of 90% (the XL tiers).
    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }

    pub fn height(mut self, height: ModalHeight) -> Self {
        self.height = height;
        self
    }

    /// The documented exceptions (the MCP approval, the View Matrix) keep a
    /// click outside from closing them.
    pub fn ignore_backdrop(mut self) -> Self {
        self.backdrop_closes = false;
        self
    }

    /// Closes on Escape even from a text input (the JSON editor).
    pub fn escape_from_input(mut self) -> Self {
        self.escape_from_input = true;
        self
    }

    /// The panel of the editors' modals: smaller corners and no frame
    /// (`rounded-lg`).
    pub fn plain(mut self) -> Self {
        self.plain = true;
        self
    }

    /// Takes the focus when the modal opens, instead of the panel.
    pub fn initial_focus(mut self, focus: &FocusHandle) -> Self {
        self.initial_focus = Some(focus.clone());
        self
    }

    pub fn on_close(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(handler));
        self
    }
}

impl Styled for Modal {
    /// Styles the panel: a background colours the panel, the rest (padding,
    /// gap) the content in it.
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for Modal {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

struct State {
    focus: FocusHandle,
    scroll: ScrollHandle,
    /// Whether an IME was composing when the last Escape was pressed.
    composing: Rc<Cell<bool>>,
    /// Whether the last press on the backdrop may close the modal.
    armed: Rc<Cell<bool>>,
}

impl State {
    fn new(initial: Option<FocusHandle>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let previous: Option<WeakFocusHandle> = window.focused(cx).map(|focus| focus.downgrade());
        let target = initial.unwrap_or_else(|| focus.clone());
        window.defer(cx, move |window, cx| window.focus(&target, cx));
        layers::push(LayerKind::Modal, previous, window, cx, closed);
        Self { focus, scroll: ScrollHandle::new(), composing: Rc::default(), armed: Rc::default() }
    }
}

/// A modal is gone: the focus it remembered goes to the modals opened after
/// it that remembered something inside it, or back where it was.
fn closed(removed: Layer, at: usize, rest: &mut [Layer], window: &mut Window, cx: &mut App) {
    let mut covered = false;
    for layer in rest.iter_mut().skip(at).filter(|layer| layer.kind == LayerKind::Modal) {
        covered = true;
        let gone = layer
            .previous
            .as_ref()
            .and_then(WeakFocusHandle::upgrade)
            .is_none_or(|focus| !focus.is_rendered(window));
        if gone {
            layer.previous = removed.previous.clone();
        }
    }
    // A focus the caller has since put somewhere else stays there.
    let elsewhere = window.focused(cx).is_some_and(|focus| focus.is_rendered(window));
    if !covered
        && !elsewhere
        && let Some(previous) = removed.previous.and_then(|focus| focus.upgrade())
    {
        window.focus(&previous, cx);
    }
}

/// Whether the focused input has text an IME is still composing.
fn composing(window: &mut Window, cx: &mut App) -> bool {
    match window.focused_input(cx) {
        Some(AnyInputState::Input(state)) => state.read(cx).is_composing(),
        Some(AnyInputState::Textarea(state)) => state.read(cx).is_composing(),
        _ => false,
    }
}

impl RenderOnce for Modal {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.palette();
        let initial = self.initial_focus;
        let state = window.use_keyed_state(self.id.clone(), cx, |window, cx| State::new(initial, window, cx));
        let layer = state.entity_id();
        let (focus, scroll, composing_flag, armed) = {
            let state = state.read(cx);
            (state.focus.clone(), state.scroll.clone(), state.composing.clone(), state.armed.clone())
        };
        // A focused control that goes away (another tab, a removed row) would
        // leave the keys nowhere.
        let lost = focus.clone();
        window.defer(cx, move |window, cx| {
            if layers::is_top_modal(layer, window, cx)
                && lost.is_rendered(window)
                && !lost.contains_focused(window, cx)
            {
                window.focus(&lost, cx);
            }
        });

        let area = crate::shell::content_bounds(window, cx);
        let rem_size = window.rem_size();
        let max_width = area.size.width * if self.wide { 0.95 } else { 0.9 };
        let height = match self.height {
            ModalHeight::Content => None,
            ModalHeight::Fraction(fraction) => Some(area.size.height * fraction),
            ModalHeight::AtMost(rems, fraction) => {
                Some(rems.to_pixels(rem_size).min(area.size.height * fraction))
            }
        };
        let on_close = self.on_close;
        let escape_from_input = self.escape_from_input;
        let plain = self.plain;
        let close_on_escape = on_close.clone();

        let mut style = self.style;
        let background = style.background.take();
        let mut content = div().id(child_id(&self.id, "content")).flex().flex_col();
        content.style().refine(&style);
        let content = content.children(self.children);

        let seen = composing_flag.clone();
        let released = composing_flag.clone();
        let panel = surface_text(div(), TEXT_BASE, relative(1.5), window, cx)
            .id(self.id.clone())
            .test_support()
            .role(Role::Dialog)
            .aria_label(self.label)
            .occlude()
            .relative()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w(self.width)
            .max_w(max_width)
            .when_some(height, |this, height| this.h(height))
            .max_h(height.unwrap_or(area.size.height * CONTENT_MAX_HEIGHT))
            .overflow_hidden()
            .map(|this| {
                if plain {
                    this.rounded(RADIUS_LG)
                } else {
                    this.rounded(RADIUS_2XL).border_rem(1.).border_color(palette.edge)
                }
            })
            .bg(palette.surface_alt)
            .map(|mut this| {
                if background.is_some() {
                    this.style().background = background;
                }
                this
            })
            .text_color(palette.content)
            .shadow(Elevation::Modal.shadows(window))
            // Before the input's own Escape, which ends the composition.
            // Set here and cleared when the key comes up.
            .capture_action(move |_: &Escape, window, cx| {
                if composing(window, cx) {
                    seen.set(true);
                }
            })
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let keystroke = &event.keystroke;
                let modifiers = keystroke.modifiers;
                let typing = window.context_stack().iter().any(|context| context.contains("Input"));
                if keystroke.key == "escape" && !modifiers.modified() {
                    cx.stop_propagation();
                    let form_select =
                        window.context_stack().iter().any(|context| context.contains(FORM_SELECT_CONTEXT));
                    if composing_flag.take()
                        || !layers::is_top_modal(layer, window, cx)
                        || ((typing || form_select) && !escape_from_input)
                    {
                        return;
                    }
                    if let Some(close) = &close_on_escape {
                        close(window, cx);
                    }
                    return;
                }
                // AltGr on Windows reports Control and Alt and asks for the
                // character; Option on macOS types one with Alt held.
                let types = typing
                    && keystroke.key_char.is_some()
                    && (event.prefer_character_input
                        || !(modifiers.control || modifiers.platform || modifiers.function));
                if types {
                    window.prevent_default();
                } else {
                    cx.stop_propagation();
                }
            })
            .on_key_up(move |_, _, cx| {
                released.set(false);
                cx.stop_propagation();
            })
            .child(scroll_area(child_id(&self.id, "scroll"), &scroll, content))
            .focus_trap(self.id.clone(), &focus);

        let press = armed.clone();
        let overlay = div()
            .id(child_id(&self.id, "backdrop"))
            .test_support()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .w(area.size.width)
            .h(area.size.height)
            .bg(backdrop())
            // A press that closes a popover or a list does not close the modal
            // too.
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                press.set(!layers::has_popover(window, cx));
            })
            .when_some(on_close.filter(|_| self.backdrop_closes), |this, close| {
                this.on_click(move |_, window, cx| {
                    if armed.get() {
                        close(window, cx);
                    }
                })
            })
            .child(panel);

        layered(anchored().position(area.origin).child(overlay))
            .with_priority(layers::priority(layer, window, cx))
    }
}
