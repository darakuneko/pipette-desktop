// SPDX-License-Identifier: GPL-2.0-or-later
//! The banner saying that syncing stopped because Google Drive needs a newer
//! sync format than this app's (SyncUpdateBanner.tsx). The owner shows it at
//! the top of the window while the format is newer, until it is closed; it
//! stays closed until the app restarts.

use gpui_kit::{App, ClickEvent, IntoElement as _, ParentElement as _, Window};

use crate::components::{Banner, BannerTone, Button};
use crate::i18n::Translate as _;

/// The page the banner's button opens.
pub const RELEASES_URL: &str = "https://github.com/darakuneko/pipette-desktop/releases/latest";

/// `open` is given the click that asks for [`RELEASES_URL`]; `dismiss` closes
/// the banner.
pub fn sync_update_banner(
    cx: &App,
    open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    dismiss: impl Fn(&mut Window, &mut App) + 'static,
) -> Banner {
    let mut banner =
        Banner::new("sync-update-banner", BannerTone::Warning, cx.t("sync.updateBanner.message"))
            .on_dismiss(dismiss);
    banner.extend([Button::new("sync-update-download", cx.t("sync.updateBanner.openDownloadPage"))
        .on_click(open)
        .into_any_element()]);
    banner
}
