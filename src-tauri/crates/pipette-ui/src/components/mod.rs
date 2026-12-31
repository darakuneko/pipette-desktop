// SPDX-License-Identifier: GPL-2.0-or-later
//! The app's controls. Each takes a stable element id, which tests and the
//! accessibility tree find it by, and reads the theme while it renders.
//!
//! None of them holds app state: the caller passes the value in and gets the
//! request to change it back. Where a control has state of its own (the text
//! of an input, a slider's drag), the owner keeps that entity.

mod banner;
mod button;
mod cached;
mod card;
mod checkbox;
mod confirm_button;
mod confirm_flash;
mod describe;
mod disclosure_row;
mod floating;
mod hover_bubble;
mod icon;
mod icon_button;
mod layers;
mod modal;
mod modal_header;
mod modal_parts;
mod number_input;
mod popover;
mod row_list;
mod scroll;
mod select;
mod select_listbox;
mod select_options;
mod slider;
mod surface;
mod tabs;
mod text_input;
mod textarea;
mod toggle;
mod toggle_row;
mod tooltip;

pub use banner::{Banner, BannerTone, ERROR_DISMISS};
pub use button::{Button, ButtonVariant};
pub use cached::{cached_view, layered};
pub(crate) use card::Card;
pub use checkbox::Checkbox;
pub use confirm_button::{ConfirmAction, ConfirmButton};
pub(crate) use confirm_flash::Confirmed;
pub use describe::Describe;
pub use disclosure_row::DisclosureRow;
pub use hover_bubble::HoverBubble;
pub use icon::Icon;
pub use icon_button::{IconButton, IconButtonTone};
pub(crate) use layers::modal_count;
pub use layers::modal_open;
pub use modal::{Modal, ModalHeight};
pub use modal_header::{ModalHeader, ModalHeaderStyle};
pub use modal_parts::{ModalBody, ModalFooter, TabPanel};
pub use number_input::{NumberEvent, NumberInput, NumberState, new_number_state};
pub use popover::{Popover, PopoverAlign, PopoverSide};
pub use row_list::{ListRow, RowList};
pub(crate) use scroll::{sideways, with_scrollbar};
pub use select::{ListSide, Select, SelectKind};
pub use select_options::{SelectOption, SelectOptions, SelectTag};
pub use slider::{Slider, SliderEvent, SliderState, SliderValue, new_slider_state};
pub use tabs::{TabBar, TabStyle};
pub use text_input::{NameInput, TextInput, new_input_state};
pub use textarea::{TextArea, new_textarea_state};
pub use toggle::Toggle;
pub use toggle_row::ToggleRow;
pub use tooltip::{Placed, Side, Tooltip, TooltipAlign, bubble_position};

use std::sync::Arc;

use gpui_kit::{
    AbsoluteLength, App, Context, ElementId, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    SharedString, Styled, TestSupportExt as _, Window, div,
};

use crate::metrics::rem;
use crate::theme::ActivePalette as _;

/// Changes an entity and redraws what reads it: the body of most control
/// callbacks, `view.change(cx, |view| view.open = false)`.
pub trait ChangeEntity<T> {
    fn change(&self, cx: &mut App, change: impl FnOnce(&mut T, &mut Context<T>));
}

impl<T: 'static> ChangeEntity<T> for Entity<T> {
    fn change(&self, cx: &mut App, change: impl FnOnce(&mut T, &mut Context<T>)) {
        self.update(cx, |this, cx| {
            change(this, cx);
            cx.notify();
        });
    }
}

/// Border widths in rem, so that borders follow the UI zoom.
pub trait RemStyled: Styled + Sized {
    /// A border of `px` design pixels on every side.
    fn border_rem(mut self, px: f32) -> Self {
        let width = Some(AbsoluteLength::from(rem(px)));
        let widths = &mut self.style().border_widths;
        widths.top = width;
        widths.right = width;
        widths.bottom = width;
        widths.left = width;
        self
    }

    fn border_top_rem(mut self, px: f32) -> Self {
        self.style().border_widths.top = Some(rem(px).into());
        self
    }

    fn border_bottom_rem(mut self, px: f32) -> Self {
        self.style().border_widths.bottom = Some(rem(px).into());
        self
    }
}

impl<T: Styled> RemStyled for T {}

/// The id of the part `name` of the component `id`, such as a banner's
/// `close` button or a tooltip's `bubble`.
pub fn child_id(id: &ElementId, name: impl Into<SharedString>) -> ElementId {
    ElementId::NamedChild(Arc::new(id.clone()), name.into())
}

/// `element`, a control or a label that shows `text`, able to shrink where its
/// text can be broken. GPUI has no smallest width of the longest word, as CSS
/// has: squeezed, it breaks a word anywhere. A text without a place to break
/// (no space, and no character a line may break beside) is kept on one line,
/// and the element is not shrunk below it unless told to (`min_w_0`,
/// `truncate`).
pub(crate) fn keeping_words<E: Styled>(element: E, text: &str) -> E {
    if text.chars().any(|c| c.is_whitespace() || c >= '\u{2E80}') {
        element.min_w_0()
    } else {
        element.whitespace_nowrap()
    }
}

/// The focus handle of the control `id`, the same one in every frame.
pub(crate) fn keyed_focus(id: &ElementId, window: &mut Window, cx: &mut App) -> FocusHandle {
    window.use_keyed_state(child_id(id, "focus"), cx, |_, cx| cx.focus_handle()).read(cx).clone()
}

/// The accent ring around a control that the keyboard focused; a child of the
/// control, which must be `relative`.
pub(crate) fn focus_ring(
    handle: &FocusHandle,
    radius_px: f32,
    window: &Window,
    cx: &App,
) -> Option<impl IntoElement + use<>> {
    let shown = handle.is_focused(window) && window.last_input_was_keyboard();
    let accent = cx.palette().accent;
    shown.then(|| {
        div()
            .id("focus-ring")
            .test_support()
            .absolute()
            .top(rem(-2.))
            .right(rem(-2.))
            .bottom(rem(-2.))
            .left(rem(-2.))
            .border_rem(2.)
            .border_color(accent)
            .rounded(rem(radius_px + 2.))
    })
}
