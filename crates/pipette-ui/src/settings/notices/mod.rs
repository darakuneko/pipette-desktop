// SPDX-License-Identifier: GPL-2.0-or-later
//! The startup notices and the update window.
//!
//! The owner fetches the notices (`pipette_notification`), writes their dates
//! and:
//!
//! - at startup, shows [`NoticeDialog`] with [`unseen`] notices when there are
//!   any, and writes [`seen`] to the app's config once it is closed;
//! - for the Notification tab, gives [`recent`] notices;
//! - shows [`UpdateDialog`] and [`sync_update_banner`] as their docs say.

mod banner;
mod list;
mod update;
mod window;

use gpui_kit::{Styled as _, Window};
use pipette_js_json::Value;
use pipette_notification::{AppNotification, date_parse_ms};

use super::model::Write;
use crate::components::ModalBody;
use crate::metrics::{MODAL_HEIGHT_80VH, space};

pub use banner::{RELEASES_URL, sync_update_banner};
pub(super) use list::{ListStyle, notice_list};
pub use update::{InstallPhase, UpdateCheck, UpdateDialog, UpdateError, UpdateEvent, UpdatePrompt};
pub use window::{NoticeDialog, NoticeEvent};

/// The part of a notice or update window under its title, which scrolls
/// once the window would be higher than 80% of the app's window.
fn scrolling_body(id: &'static str, window: &Window) -> ModalBody {
    // The panel's padding and the title's row.
    let frame = space(24.).to_pixels(window.rem_size());
    ModalBody::new(id)
        .px(space(0.))
        .pb(space(0.))
        .max_h(window.viewport_size().height * MODAL_HEIGHT_80VH - frame)
}

/// How many notices the Notification tab shows.
const RECENT: usize = 3;

/// One notice as it is shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub title: String,
    pub body: String,
    /// The kind as the notice names it.
    pub kind: String,
    /// The day it was published, as `YYYY-MM-DD` in local time.
    pub date: String,
}

fn time(notice: &AppNotification) -> i64 {
    date_parse_ms(&notice.published_at).unwrap_or_default()
}

fn newest_first(notices: &mut [AppNotification]) {
    notices.sort_by_key(|notice| std::cmp::Reverse(time(notice)));
}

/// The notices as they are shown; `day` writes a publication date.
pub fn shown(notices: &[AppNotification], day: impl Fn(&str) -> String) -> Vec<Notice> {
    notices
        .iter()
        .map(|notice| Notice {
            title: notice.title.clone(),
            body: notice.body.clone(),
            kind: notice.kind.clone(),
            date: day(&notice.published_at),
        })
        .collect()
}

/// The newest notices, for the Notification tab.
pub fn recent(all: &[AppNotification]) -> Vec<AppNotification> {
    let mut notices = all.to_vec();
    newest_first(&mut notices);
    notices.truncate(RECENT);
    notices
}

/// The notices published after `last_seen`, the newest first: what the
/// startup window shows.
pub fn unseen(all: &[AppNotification], last_seen: Option<&str>) -> Vec<AppNotification> {
    let since = last_seen.and_then(date_parse_ms).unwrap_or_default();
    let mut notices: Vec<_> = all.iter().filter(|notice| time(notice) > since).cloned().collect();
    newest_first(&mut notices);
    notices
}

/// What closing the startup window writes: the date of the newest notice it
/// showed.
pub fn seen(shown: &[AppNotification]) -> Option<Write> {
    shown.first().map(|newest| ("lastNotificationSeen", Value::from(newest.published_at.as_str())))
}
