// SPDX-License-Identifier: GPL-2.0-or-later
//! A link as these windows write one, underlined in the accent colour: a
//! button that reads as a link.

use gpui_kit::base::Button as BaseButton;
use gpui_kit::prelude::*;
use gpui_kit::{App, ElementId, IntoElement, Role, SharedString, Window, div};

use crate::components::{focus_ring, keyed_focus};
use crate::metrics::space;
use crate::rows::Click;
use crate::theme::{ActivePalette as _, color::with_alpha};

pub(super) fn link(
    id: &'static str,
    text: SharedString,
    on_click: Click,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let id = ElementId::Name(id.into());
    let focus = keyed_focus(&id, window, cx);
    let accent = cx.palette().accent;
    BaseButton::new(id)
        .track_focus(&focus)
        .role(Role::Link)
        .accessibility_label(text.clone())
        .relative()
        .cursor_pointer()
        // Room for the underline where the link ends a clipped area.
        .pb(space(0.5))
        .text_color(accent)
        .underline()
        .hover(move |style| style.text_color(with_alpha(accent, 0.8)))
        .on_click(move |event, window, cx| on_click(event, window, cx))
        .child(div().child(text))
        .children(focus_ring(&focus, 0., window, cx))
}
