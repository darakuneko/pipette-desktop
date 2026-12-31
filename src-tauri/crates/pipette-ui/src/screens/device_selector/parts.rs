// SPDX-License-Identifier: GPL-2.0-or-later
//! The pieces of the device list's card: its header and tabs, the rows of the
//! lists and the buttons under them.

use gpui_kit::base::Button as BaseButton;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Context, Div, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    ScrollHandle, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::{DeviceSelector, FileKind, LIST_HEIGHT, RING, Tab};
use crate::assets::IconName;
use crate::components::{Icon, RemStyled as _, focus_ring, keyed_focus};
use crate::i18n::Translate as _;
use crate::metrics::{
    ICON_MD, ICON_SM, LINE_LG, LINE_SM, LINE_XS, RADIUS_LG, RADIUS_LG_PX, RADIUS_MD, TEXT_2XS, TEXT_SM,
    TEXT_XL, TEXT_XS, rem, space,
};
use crate::screens::tracked::tracked;
use crate::theme::{ActivePalette as _, color::with_alpha};

/// `button` with the ring of the app's controls while the keys focus it.
fn ringed(
    button: BaseButton,
    id: impl Into<ElementId>,
    radius_px: f32,
    window: &mut Window,
    cx: &mut App,
) -> BaseButton {
    let focus = keyed_focus(&id.into(), window, cx);
    button.track_focus(&focus).relative().children(focus_ring(&focus, radius_px, window, cx))
}

/// The second line of a row.
pub(super) enum Detail {
    /// Ids and dates, in the code font.
    Code(String),
    /// A sentence.
    Text(SharedString),
}

impl DeviceSelector {
    /// The box a list scrolls in, of one height whatever it holds.
    pub(super) fn list_box(id: &'static str, scroll: &ScrollHandle) -> Stateful<Div> {
        div()
            .id(id)
            // Room inside for the focus ring of a row, which the scrolling
            // would cut off; the list takes the same place as without it.
            .h(rem(LIST_HEIGHT + 2. * RING))
            .m(rem(-RING))
            .p(rem(RING))
            .overflow_y_scroll()
            .track_scroll(scroll)
            .flex()
            .flex_col()
            .gap(space(2.))
            .pb(space(2.) + rem(RING))
            .pr(space(1.) + rem(RING))
    }

    /// A small button of a list's heading with the focus ring.
    pub(super) fn ringed_small(
        button: BaseButton,
        id: &'static str,
        window: &mut Window,
        cx: &mut App,
    ) -> BaseButton {
        ringed(button, id, RADIUS_LG_PX, window, cx)
    }

    /// The title with the buttons of the Data and Settings windows, off while
    /// a keyboard is being opened.
    pub(super) fn header(
        &self,
        connecting: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let button = |id: &'static str, icon: IconName, label: SharedString| {
            BaseButton::new(id)
                .disabled(connecting)
                .accessibility_label(label.clone())
                .flex()
                .items_center()
                .gap(space(1.5))
                .rounded(RADIUS_LG)
                .border_rem(1.)
                .border_color(with_alpha(palette.edge, 0.))
                .px(space(2.5))
                .py(space(1.5))
                .text_size(TEXT_SM)
                .line_height(LINE_SM)
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette.content_muted)
                .map(|this| {
                    if connecting {
                        this.opacity(0.5)
                    } else {
                        this.cursor_pointer().hover(move |style| {
                            style
                                .border_color(palette.edge)
                                .bg(palette.surface_dim)
                                .text_color(palette.content_secondary)
                        })
                    }
                })
                .child(Icon::new(icon).size(ICON_SM).color(palette.content_muted))
                .child(label)
        };
        let data = button("data-button", IconName::Database, cx.t("dataModal.title"))
            .on_click(cx.listener(|this, _, window, cx| this.open_data(window, cx)));
        let data = ringed(data, "data-button", RADIUS_LG_PX, window, cx);
        let settings = button("settings-button", IconName::Settings, cx.t("settings.title"))
            .on_click(cx.listener(|this, _, window, cx| this.open_settings(window, cx)));
        let settings = ringed(settings, "settings-button", RADIUS_LG_PX, window, cx);
        div()
            .mb(space(7.))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(TEXT_XL)
                    .line_height(LINE_LG)
                    .font_weight(FontWeight::BOLD)
                    .text_color(palette.content)
                    .child(cx.t("app.title")),
            )
            .child(div().flex().items_center().gap(space(1.)).child(data).child(settings))
    }

    pub(super) fn tabs(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let tab = |id: &'static str, value: Tab, label: SharedString, cx: &mut Context<Self>| {
            let active = self.tab == value;
            BaseButton::new(id)
                .accessibility_label(label.clone())
                .role(Role::Tab)
                .aria_selected(active)
                .flex_1()
                .flex()
                .justify_center()
                .rounded(RADIUS_MD)
                .px(space(3.))
                .py(space(1.5))
                .text_size(TEXT_SM)
                .line_height(LINE_SM)
                .font_weight(FontWeight::MEDIUM)
                .cursor_pointer()
                .map(|this| {
                    if active {
                        this.bg(palette.surface).text_color(palette.content)
                    } else {
                        this.text_color(palette.content_muted)
                            .hover(|style| style.text_color(palette.content_secondary))
                    }
                })
                .on_click(cx.listener(move |this, _, _, cx| this.set_tab(value, cx)))
                .child(label)
        };
        let keyboard = tab("tab-keyboard", Tab::Keyboard, cx.t("app.keyboardTab"), cx);
        let keyboard = ringed(keyboard, "tab-keyboard", 6., window, cx);
        let file = tab("tab-file", Tab::File, cx.t("app.fileTab"), cx);
        let file = ringed(file, "tab-file", 6., window, cx);
        let analyze = tab("tab-analyze", Tab::Analyze, cx.t("app.analyzeTab"), cx);
        let analyze = ringed(analyze, "tab-analyze", 6., window, cx);
        div()
            .id("device-tabs")
            .role(Role::TabList)
            .mb(space(4.))
            .flex()
            .gap(space(1.))
            .rounded(RADIUS_LG)
            .bg(palette.surface_dim)
            .p(space(1.))
            .child(keyboard)
            .child(file)
            .child(analyze)
    }

    pub(super) fn section_title(&self, text: SharedString, cx: &App) -> impl IntoElement + use<> {
        div()
            .mb(space(2.5))
            .pl(space(0.5))
            .text_size(TEXT_2XS)
            .line_height(rem(15.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(cx.palette().content_muted)
            // `tracking-widest`: 0.1em of the text's 10px.
            .child(tracked(&text.to_uppercase(), rem(1.)))
    }

    pub(super) fn entry(
        &self,
        id: impl Into<ElementId>,
        label: SharedString,
        name: SharedString,
        detail: Detail,
        window: &mut Window,
        cx: &mut App,
    ) -> BaseButton {
        let id: ElementId = id.into();
        let palette = cx.palette();
        let group = SharedString::from("device-entry");
        let second =
            div().mt(space(0.5)).text_size(TEXT_XS).line_height(LINE_XS).text_color(palette.content_muted);
        let second = match detail {
            // `tracking-wide`: 0.025em of the text's 12px.
            Detail::Code(text) => {
                second.font_family(cx.theme().mono_font_family.clone()).child(tracked(&text, rem(0.3)))
            }
            Detail::Text(text) => second.child(text),
        };
        let button = BaseButton::new(id.clone())
            .accessibility_label(label)
            .group(group.clone())
            .flex()
            .flex_shrink_0()
            .w_full()
            .items_center()
            .gap(space(3.5))
            .rounded(RADIUS_LG)
            .border_rem(1.)
            .border_color(palette.edge)
            .p(space(3.5))
            .cursor_pointer()
            .hover(move |style| style.border_color(palette.accent).bg(with_alpha(palette.accent, 0.1)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .items_start()
                    .child(
                        div()
                            .text_size(rem(16.))
                            .line_height(rem(24.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.content)
                            .child(name),
                    )
                    .child(second),
            )
            .child(
                div()
                    .opacity(0.2)
                    .group_hover(group, |style| style.opacity(0.6))
                    .child(Icon::new(IconName::ChevronRight).size(ICON_MD).color(palette.content_muted)),
            );
        ringed(button, id, RADIUS_LG_PX, window, cx)
    }

    /// The dashed button under a list that loads a file.
    pub(super) fn load_button(
        &self,
        id: &'static str,
        kind: FileKind,
        label: SharedString,
        disabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let button = BaseButton::new(id)
            .accessibility_label(label.clone())
            .disabled(disabled)
            .flex()
            .w_full()
            .items_center()
            .justify_start()
            .gap(space(3.))
            .rounded(RADIUS_LG)
            .border_rem(1.)
            .border_dashed()
            .border_color(palette.edge)
            .p(space(3.))
            .text_size(TEXT_SM)
            .line_height(LINE_SM)
            .text_color(palette.content_muted)
            .when(disabled, |this| this.opacity(0.5))
            .when(!disabled, |this| {
                this.cursor_pointer().hover(move |style| {
                    style
                        .border_color(palette.edge_strong)
                        .bg(palette.surface_dim)
                        .text_color(palette.content_secondary)
                })
            })
            .on_click(cx.listener(move |this, _, _, cx| this.open_file(kind, cx)))
            .child(label);
        ringed(button, id, RADIUS_LG_PX, window, cx)
    }

    pub(super) fn separator(cx: &App) -> impl IntoElement + use<> {
        div().mb(space(4.)).border_top_rem(1.).border_color(cx.palette().edge_subtle)
    }
}
