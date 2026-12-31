// SPDX-License-Identifier: GPL-2.0-or-later
//! The window's frame: the app's own title bar where the system draws none,
//! the content, and the status bar at the bottom.

use gpui_kit::component::window_paddings;
use gpui_kit::{
    AnyElement, App, Bounds, Decorations, ElementId, InteractiveElement as _, IntoElement, ParentElement,
    Pixels, RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div, point, relative, size,
};

use crate::components::RemStyled as _;
use crate::metrics::{LINE_XS, TEXT_XS, rem, space, to_pixels};
use crate::theme::ActivePalette as _;
use crate::title_bar::{TITLE_BAR_HEIGHT_PX, TitleBar};

/// When the app draws its own title bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg(feature = "test-support")]
pub enum TitleBarMode {
    /// When the system leaves the window undecorated (Wayland without
    /// server-side decorations).
    #[default]
    Auto,
    /// Always; for the gallery and the tests, whose windows the system
    /// decorates.
    Always,
}

#[cfg(feature = "test-support")]
impl gpui_kit::Global for TitleBarMode {}

#[cfg(feature = "test-support")]
pub fn set_title_bar_mode(mode: TitleBarMode, cx: &mut App) {
    cx.set_global(mode);
    cx.refresh_windows();
}

fn draws_title_bar(window: &Window, cx: &App) -> bool {
    #[cfg(feature = "test-support")]
    if cx.try_global::<TitleBarMode>() == Some(&TitleBarMode::Always) {
        return true;
    }
    #[cfg(not(feature = "test-support"))]
    let _ = cx;
    matches!(window.window_decorations(), Decorations::Client { .. })
}

/// The part of the window that overlays may cover: inside the shadow of a
/// client-decorated window and below the app's own title bar.
pub fn content_bounds(window: &Window, cx: &App) -> Bounds<Pixels> {
    let viewport = window.viewport_size();
    let padding = window_paddings(window);
    let title =
        if draws_title_bar(window, cx) { to_pixels(TITLE_BAR_HEIGHT_PX, window) } else { Pixels::ZERO };
    Bounds::new(
        point(padding.left, padding.top + title),
        size(
            viewport.width - padding.left - padding.right,
            viewport.height - padding.top - padding.bottom - title,
        ),
    )
}

/// The whole content of a window.
#[derive(IntoElement)]
pub struct WindowShell {
    title: SharedString,
    status: Option<AnyElement>,
    children: Vec<AnyElement>,
}

impl WindowShell {
    /// `title` shows in the app's own title bar.
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self { title: title.into(), status: None, children: Vec::new() }
    }

    /// The bar along the bottom, usually a [`StatusBar`].
    pub fn status_bar(mut self, status: impl IntoElement) -> Self {
        self.status = Some(status.into_any_element());
        self
    }
}

impl ParentElement for WindowShell {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for WindowShell {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.palette();
        let title_bar = draws_title_bar(window, cx).then(|| TitleBar::new(self.title));
        div()
            .id("window-shell")
            .size_full()
            .flex()
            .flex_col()
            .bg(palette.surface)
            .text_color(palette.content)
            // The stylesheet's base line height.
            .line_height(relative(1.5))
            .children(title_bar)
            .child(
                div()
                    .id("window-content")
                    .test_support()
                    .role(Role::Main)
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .children(self.children),
            )
            .children(self.status)
    }
}

/// The bar along the bottom of a window (StatusBar.tsx): texts on the left,
/// controls on the right.
#[derive(IntoElement)]
pub struct StatusBar {
    id: ElementId,
    left: Vec<AnyElement>,
    right: Vec<AnyElement>,
}

impl StatusBar {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self { id: id.into(), left: Vec::new(), right: Vec::new() }
    }

    pub fn left(mut self, element: impl IntoElement) -> Self {
        self.left.push(element.into_any_element());
        self
    }

    pub fn right(mut self, element: impl IntoElement) -> Self {
        self.right.push(element.into_any_element());
        self
    }
}

impl RenderOnce for StatusBar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.palette();
        let group = || div().flex().items_center().gap(space(3.));
        div()
            .id(self.id)
            .test_support()
            .role(Role::Footer)
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(space(3.))
            .px(space(4.))
            .py(space(1.5))
            .border_top_rem(1.)
            .border_color(palette.edge)
            .bg(palette.surface_alt)
            .text_size(TEXT_XS)
            .line_height(LINE_XS)
            .text_color(palette.content_secondary)
            .whitespace_nowrap()
            // In a narrow window the left gives way first, down to the least
            // width of its items, then what may be cut short on the right. What
            // still does not fit covers texts, never a control: a control drawn
            // over another would take its clicks.
            .child(group().flex_1().children(self.left))
            .child(group().min_w_0().justify_end().children(self.right))
    }
}

/// The `|` between the items of the status bar.
pub fn status_separator(cx: &App) -> impl IntoElement + use<> {
    // The width the line has in the shipped app: some fonts give `|` much room
    // at its sides, which over a full bar leaves the items too little.
    div().flex().flex_shrink_0().justify_center().w(rem(3.)).text_color(cx.palette().edge).child("|")
}
