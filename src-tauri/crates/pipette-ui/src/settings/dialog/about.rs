// SPDX-License-Identifier: GPL-2.0-or-later
//! The About tab (AboutTabContent.tsx, AboutUpdateCheck.tsx).

use std::sync::{Arc, LazyLock};

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, FontWeight, Image, ImageFormat, IntoElement, ScrollHandle, SharedString,
    TestSupportExt as _, Window, div, img,
};

use super::super::legal::LEGAL_SECTIONS;
use super::super::link::link;
use super::parts::{text_sm, with_text};
use super::{SettingsDialog, SettingsEvent, UpdateCheck, UpdateCheckState};
use crate::components::{Button, RemStyled as _, with_scrollbar};
use crate::i18n::{Args, Translate as _};
use crate::metrics::{LINE_LG, RADIUS_LG, TEXT_LG, TEXT_XS, rem, space};
use crate::theme::ActivePalette as _;

type Cx<'a> = Context<'a, SettingsDialog>;

static APP_ICON: LazyLock<Arc<Image>> = LazyLock::new(|| {
    let bytes = include_bytes!("../../../../../../src/renderer/assets/app-icon.png");
    Arc::new(Image::from_bytes(ImageFormat::Png, bytes.to_vec()))
});

fn update_check(this: &SettingsDialog, window: &mut Window, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let state = &this.update_check;
    let button = Button::new("about-update-check", cx.t("update.about.check"))
        .disabled(!this.props.features.update_check || *state == UpdateCheckState::Checking)
        .on_click(cx.listener(|this, _, _, cx| {
            this.update_check = UpdateCheckState::Checking;
            cx.emit(SettingsEvent::CheckForUpdate);
            cx.notify();
        }));
    let mut open = None;
    let result: Option<SharedString> = match state {
        UpdateCheckState::Idle => None,
        UpdateCheckState::Checking => Some(cx.t("update.about.checking")),
        UpdateCheckState::Done(UpdateCheck::Disabled) => Some(cx.t("update.about.disabled")),
        UpdateCheckState::Done(UpdateCheck::UpToDate) => Some(cx.t("update.about.upToDate")),
        UpdateCheckState::Done(UpdateCheck::Failed(code)) => Some(cx.t(code.key())),
        UpdateCheckState::Done(UpdateCheck::Available { version, skipped, .. }) => {
            let args = Args::new().with("version", version.as_str());
            let text = cx.t_args("update.about.open", &args);
            open = Some(link(
                "about-update-open",
                text,
                Box::new(cx.listener(|this, _, _, cx| this.open_update(cx))),
                window,
                cx,
            ));
            let key = if *skipped { "update.about.availableSkipped" } else { "update.about.available" };
            Some(cx.t_args(key, &args))
        }
    };
    let result = result.map(|text| {
        with_text(text_sm().id("about-update-result"), text)
            .text_center()
            .text_color(palette.content_muted)
            .test_support()
    });
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(space(2.))
        .child(button)
        .children(result)
        .children(open.map(|link| text_sm().child(link)))
        .into_any_element()
}

fn legal(window: &mut Window, cx: &mut Cx) -> AnyElement {
    let scroll =
        window.use_keyed_state("about-legal-scroll", cx, |_, _| ScrollHandle::new()).read(cx).clone();
    let palette = cx.palette();
    let sections = LEGAL_SECTIONS.iter().enumerate().map(|(index, (title, paragraphs))| {
        div()
            .id(("about-legal-section", index))
            .test_support()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(space(2.))
            .child(text_sm().font_weight(FontWeight::MEDIUM).text_color(palette.content).child(*title))
            .children(paragraphs.iter().map(|paragraph| {
                // `leading-relaxed`.
                div()
                    .text_size(TEXT_XS)
                    .line_height(rem(19.5))
                    .text_color(palette.content_muted)
                    .child(*paragraph)
            }))
    });
    let text = div()
        .id("about-legal-content")
        .test_support()
        .flex()
        .flex_col()
        .gap(space(4.))
        .max_h(space(60.))
        .overflow_y_scroll()
        .track_scroll(&scroll)
        .p(space(4.))
        .rounded(RADIUS_LG)
        .border_rem(1.)
        .border_color(palette.edge)
        .bg(palette.surface)
        .children(sections);
    with_scrollbar("about-legal-scrollbar".into(), &scroll, text).flex_none().into_any_element()
}

pub(super) fn view(this: &SettingsDialog, window: &mut Window, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let muted = |id: &'static str, text: SharedString| {
        with_text(text_sm().id(id), text).text_color(palette.content_muted).test_support()
    };
    let version =
        cx.t_args("settings.about.version", &Args::new().with("version", this.props.app_version.as_str()));
    let license_name = cx.t("settings.about.licenseValue").to_string();
    let license = cx.t_args("settings.about.license", &Args::new().with("license", license_name));
    let head = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(space(3.))
        .child(img(APP_ICON.clone()).size(space(16.)))
        .child(
            with_text(div().id("about-app-name"), "Pipette".into())
                .text_size(TEXT_LG)
                .line_height(LINE_LG)
                .font_weight(FontWeight::BOLD)
                .text_color(palette.content)
                .test_support(),
        )
        .child(muted("about-app-version", version))
        .child(muted("about-license", license))
        .child(update_check(this, window, cx));
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(space(6.))
        .pt(space(4.))
        .child(head)
        .child(legal(window, cx))
        .into_any_element()
}
