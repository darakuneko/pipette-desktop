// SPDX-License-Identifier: GPL-2.0-or-later
//! The title bar of a window the system does not decorate: the title, the
//! window buttons the compositor supports, moving by dragging, maximizing by
//! a double click and the window menu on the right button.

use gpui_kit::base::Button as BaseButton;
use gpui_kit::{
    App, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div,
};

use crate::assets::IconName;
use crate::components::{Icon, RemStyled as _};
use crate::i18n::Translate as _;
use crate::metrics::{ICON_SM, LINE_SM, TEXT_SM, rem, space};
use crate::theme::ActivePalette as _;

pub const TITLE_BAR_HEIGHT_PX: f32 = 34.;

/// Whether the pointer went down on the bar and may start a move.
#[derive(Default)]
struct Press(bool);

#[derive(Clone, Copy)]
enum Control {
    Minimize,
    Maximize,
    Restore,
    Close,
}

impl Control {
    fn parts(self) -> (&'static str, IconName) {
        match self {
            Self::Minimize => ("title-bar-minimize", IconName::Minus),
            Self::Maximize => ("title-bar-maximize", IconName::Square),
            Self::Restore => ("title-bar-maximize", IconName::Copy),
            Self::Close => ("title-bar-close", IconName::X),
        }
    }

    fn label(self, cx: &App) -> SharedString {
        cx.t(match self {
            Self::Minimize => "titleBar.minimize",
            Self::Maximize => "titleBar.maximize",
            Self::Restore => "titleBar.restore",
            Self::Close => "common.close",
        })
    }

    fn run(self, window: &mut Window, cx: &mut App) {
        match self {
            Self::Minimize => window.minimize_window(),
            Self::Maximize | Self::Restore => window.zoom_window(),
            Self::Close => crate::state::close_window(window, cx),
        }
    }
}

#[derive(IntoElement)]
pub(crate) struct TitleBar {
    title: SharedString,
}

impl TitleBar {
    pub(crate) fn new(title: SharedString) -> Self {
        Self { title }
    }
}

impl RenderOnce for TitleBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.palette();
        let press = window.use_keyed_state("title-bar-press", cx, |_, _| Press::default());
        let supported = window.window_controls();
        let maximized = window.is_maximized();
        let controls = [
            supported.minimize.then_some(Control::Minimize),
            supported.maximize.then_some(if maximized { Control::Restore } else { Control::Maximize }),
            Some(Control::Close),
        ];
        let buttons = controls.into_iter().flatten().map(|control| {
            let (id, icon) = control.parts();
            let close = matches!(control, Control::Close);
            let hover_background = if close { palette.danger } else { palette.surface_dim };
            let hover_text = if close { palette.content_inverse } else { palette.content };
            let group = SharedString::from("window-control");
            BaseButton::new(id)
                .tab_stop(false)
                .accessibility_label(control.label(cx))
                .group(group.clone())
                .flex()
                .w(rem(TITLE_BAR_HEIGHT_PX))
                .h_full()
                .hover(move |style| style.bg(hover_background))
                // The press belongs to the button, not to a window move.
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .on_click(move |_, window, cx| control.run(window, cx))
                .child(
                    Icon::new(icon)
                        .size(ICON_SM)
                        .color(palette.content_secondary)
                        .group_hover_color(group, hover_text),
                )
        });

        let down = press.clone();
        let up = press.clone();
        let out = press.clone();
        let moved = press;
        div()
            .id("title-bar")
            .test_support()
            .role(Role::TitleBar)
            .aria_label(self.title.clone())
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .h(rem(TITLE_BAR_HEIGHT_PX))
            .border_bottom_rem(1.)
            .border_color(palette.edge)
            .bg(palette.surface_alt)
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                down.update(cx, |press, _| press.0 = true);
            })
            .on_mouse_up(MouseButton::Left, move |_, _, cx| up.update(cx, |press, _| press.0 = false))
            .on_mouse_down_out(move |_, _, cx| out.update(cx, |press, _| press.0 = false))
            .on_mouse_move(move |_, window, cx| {
                if moved.update(cx, |press, _| std::mem::take(&mut press.0)) {
                    window.start_window_move();
                }
            })
            .on_click(|event, window, _| {
                if event.click_count() == 2 {
                    window.zoom_window();
                }
            })
            .on_mouse_down(MouseButton::Right, |event, window, _| window.show_window_menu(event.position))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .pl(space(3.))
                    .text_size(TEXT_SM)
                    .line_height(LINE_SM)
                    .text_color(palette.content_secondary)
                    .child(self.title),
            )
            .child(div().flex().flex_shrink_0().h_full().children(buttons))
    }
}
