// SPDX-License-Identifier: GPL-2.0-or-later
//! The Settings and Data windows, the startup notices and the sync banner,
//! each on the app's state ([`crate::state`]). The windows show what the
//! state holds and pass on what is asked of them.

mod data;
mod notices;
mod settings;

use std::sync::atomic::{AtomicU64, Ordering};

use gpui_kit::{AnyElement, App, IntoElement as _};

pub(super) use data::{DataHost, Place};
pub(super) use notices::overlay;
pub(super) use settings::SettingsHost;

use crate::settings::notices::{RELEASES_URL, sync_update_banner};
use crate::state::settings_sync;

/// The window asked to close.
pub(super) struct Closed;

/// A number of its own for a window, which tells its answers from those of
/// an earlier one.
fn next_origin() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// The banner that asks for a newer Pipette, while Google Drive holds a newer
/// sync format and the user has not closed it.
pub(super) fn sync_banner(cx: &App) -> Option<AnyElement> {
    let model = settings_sync::existing(cx)?;
    model.read(cx).banner_shown().then(|| {
        sync_update_banner(
            cx,
            |_, _, cx| cx.open_url(RELEASES_URL),
            move |_, cx| model.update(cx, |model, cx| model.dismiss_banner(cx)),
        )
        .into_any_element()
    })
}
