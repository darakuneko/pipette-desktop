// SPDX-License-Identifier: GPL-2.0-or-later
//! What the panel tells of a condition that could not be written or read, as
//! the saved layouts' errors are told.

use gpui_kit::{AnyElement, Context, IntoElement as _};
use pipette_keyboard_stores::MAX_ANALYZE_FILTERS_PER_KEYBOARD;

use super::StorePanel;
use crate::analyze::ports::ConditionError;
use crate::components::{Banner, BannerTone, ERROR_DISMISS};
use crate::i18n::{Args, Translate as _};

/// The text of a failed save, rename or delete.
pub(super) fn write_error(error: ConditionError) -> &'static str {
    match error {
        ConditionError::Full => "analyzeFilterStore.maxEntriesReached",
        ConditionError::Failed => "analyzeFilterStore.saveFailed",
    }
}

impl StorePanel {
    /// Shows the error `key`, or with `None` takes the last one away.
    pub fn tell(&mut self, error: Option<&'static str>, cx: &mut Context<Self>) {
        self.error = error;
        cx.notify();
    }

    pub(super) fn error_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let args = Args::new().with("max", MAX_ANALYZE_FILTERS_PER_KEYBOARD as f64);
        let text = cx.t_args(self.error?, &args);
        let panel = cx.weak_entity();
        let banner = Banner::new("analyze-filter-store-error", BannerTone::Error, text)
            .dismiss_after(ERROR_DISMISS)
            .on_dismiss(move |_, cx| {
                let _ = panel.update(cx, |panel, cx| panel.tell(None, cx));
            });
        Some(banner.into_any_element())
    }
}
