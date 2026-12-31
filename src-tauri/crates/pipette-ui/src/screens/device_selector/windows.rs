// SPDX-License-Identifier: GPL-2.0-or-later
//! The Data and Settings windows of the device list, and the sync status
//! under its list.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Entity, IntoElement, Subscription, TestSupportExt as _, Window, div,
};

use super::DeviceSelector;
use crate::i18n::Translate as _;
use crate::metrics::{LINE_XS, TEXT_XS, space};
use crate::screens::settings_windows::{Closed, DataHost, Place, SettingsHost};
use crate::settings::sync::SyncState;
use crate::state::settings_sync;
use crate::theme::ActivePalette as _;

/// The windows that are open, and where the last Data window was.
#[derive(Default)]
pub(super) struct Windows {
    settings: Option<(Entity<SettingsHost>, Subscription)>,
    data: Option<(Entity<DataHost>, Subscription)>,
    place: Place,
}

impl Windows {
    /// Closes both, as leaving the device list does.
    pub(super) fn close(&mut self, cx: &App) {
        if let Some((data, _)) = self.data.take() {
            self.place = data.read(cx).place(cx);
        }
        self.settings = None;
    }

    pub(super) fn elements(&self) -> Vec<AnyElement> {
        let settings = self.settings.as_ref().map(|(host, _)| host.clone().into_any_element());
        let data = self.data.as_ref().map(|(host, _)| host.clone().into_any_element());
        settings.into_iter().chain(data).collect()
    }
}

impl DeviceSelector {
    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let host = cx.new(|cx| SettingsHost::new(window, cx));
        let closed = cx.subscribe(&host, |this: &mut Self, _, _: &Closed, cx| {
            this.windows.settings = None;
            cx.notify();
        });
        self.windows.settings = Some((host, closed));
        cx.notify();
    }

    pub(super) fn open_data(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let place = self.windows.place.clone();
        let host = cx.new(|cx| DataHost::new(place, window, cx));
        let closed = cx.subscribe(&host, |this: &mut Self, host, _: &Closed, cx| {
            this.windows.place = host.read(cx).place(cx);
            this.windows.data = None;
            cx.notify();
        });
        self.windows.data = Some((host, closed));
        cx.notify();
    }

    /// The state of the sync, once there is something to say.
    pub(super) fn sync_status(&self, cx: &App) -> Option<AnyElement> {
        let model = settings_sync::existing(cx)?;
        let state = model.read(cx).data(cx).state;
        let palette = cx.palette();
        let color = match state {
            SyncState::None => return None,
            SyncState::Pending => palette.pending,
            SyncState::Syncing | SyncState::Partial => palette.warning,
            SyncState::Synced => palette.accent,
            SyncState::Error => palette.danger,
        };
        let text = cx.t(&format!("statusBar.sync.{}", state.id()));
        Some(
            div()
                .id("device-sync-status")
                .test_support()
                .role(gpui_kit::Role::Label)
                .aria_label(text.clone())
                .mt(space(3.))
                .flex()
                .justify_center()
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .text_color(color)
                .child(text)
                .into_any_element(),
        )
    }
}
