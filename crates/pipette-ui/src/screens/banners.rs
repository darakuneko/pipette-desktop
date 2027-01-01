// SPDX-License-Identifier: GPL-2.0-or-later
//! The warnings over the connected view (AppBanners.tsx).

use gpui_kit::{AnyElement, App, IntoElement, ParentElement as _, Styled as _, div};
use pipette_session::{Mode, Snapshot};

use crate::components::{Banner, BannerTone};
use crate::i18n::Translate as _;
use crate::theme::ActivePalette as _;

/// The uid of a keyboard whose firmware sets none.
const EMPTY_UID: &str = "0x0";

pub(super) fn banners(snapshot: &Snapshot, cx: &App) -> Vec<AnyElement> {
    // The update banner stays while the keyboard is read; nothing about the
    // keyboard is shown then.
    let mut banners: Vec<AnyElement> = super::settings_windows::sync_banner(cx).into_iter().collect();
    let Some(keyboard) = &snapshot.keyboard else { return banners };
    let mode = snapshot.connection.mode();
    if let Some(mode @ (Mode::PipetteFile | Mode::Dummy)) = mode {
        let file = mode == Mode::PipetteFile;
        let text = cx.t(if file { "error.pipetteFileMode" } else { "error.dummyMode" });
        let mut banner = Banner::new("banner-mode", BannerTone::Warning, text);
        if snapshot.file.as_ref().is_some_and(|file| file.unsaved) {
            let unsaved = div().text_color(cx.palette().danger).child(cx.t("error.unsavedChanges"));
            banner = banner.child(unsaved);
        }
        banners.push(banner.into_any_element());
    }
    if mode == Some(Mode::Device) && keyboard.uid() == EMPTY_UID {
        let text = cx.t("error.exampleUid");
        banners.push(Banner::new("banner-uid", BannerTone::Warning, text).into_any_element());
    }
    let via = keyboard.data.via_protocol;
    if via > 0. && via < 9. {
        let text = cx.t("error.protocolVersion");
        banners.push(Banner::new("banner-protocol", BannerTone::Danger, text).into_any_element());
    }
    if let Some(warning) = keyboard.connection_warning {
        let text = cx.t(warning.key());
        banners.push(Banner::new("banner-connection", BannerTone::Warning, text).into_any_element());
    }
    banners
}
