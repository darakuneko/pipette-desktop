// SPDX-License-Identifier: GPL-2.0-or-later
//! The notices of the Pipette team (useStartupNotification.ts and the
//! Notification tab): fetched off the main thread, so that a start without
//! network goes on as any other, and shown until the user closes them.

use std::sync::Arc;

use gpui_kit::{App, AppContext as _, Context, Entity, Global, Task};
use pipette_net::HttpRequester;
use pipette_notification::{AppNotification, NoticeDestination, fetch_notifications};
use pipette_services::Services;
use pipette_services::e2e_run::{e2e_mark_present, notification_destination_allowed};

use super::{APP_VERSION, ConfigModel, app_state};
use crate::settings::notices;

/// Where the notices are fetched from.
#[derive(Clone)]
pub struct NoticeSource {
    pub url: String,
    pub requester: Arc<dyn HttpRequester>,
}

impl NoticeSource {
    /// The notice server, or in a build with the development tools the one
    /// its environment names.
    fn system() -> Self {
        let destination = NoticeDestination::from_process_env(cfg!(feature = "dev-tools"));
        let requester = destination.requester(&format!("Pipette/{APP_VERSION}"));
        Self { url: destination.url, requester }
    }
}

struct Held(Entity<NoticesModel>);

impl Global for Held {}

pub struct NoticesModel {
    services: Arc<Services>,
    config: Entity<ConfigModel>,
    source: Option<NoticeSource>,
    /// The notices of this start not yet seen.
    unseen: Vec<AppNotification>,
    started: bool,
    /// The fetch of this start has ended, whatever it found.
    settled: bool,
}

/// The one [`NoticesModel`] of the app.
pub fn model(cx: &mut App) -> Entity<NoticesModel> {
    if let Some(held) = cx.try_global::<Held>() {
        return held.0.clone();
    }
    let state = app_state(cx);
    let services = Arc::clone(&state.backend().services);
    let config = state.config.clone();
    let model = cx.new(|_| NoticesModel {
        services,
        config,
        source: None,
        unseen: Vec::new(),
        started: false,
        settled: false,
    });
    cx.set_global(Held(model.clone()));
    model
}

/// Fetches the notices of this start. A later call does nothing.
pub fn fetch_at_startup(cx: &mut App) {
    model(cx).update(cx, |this, cx| this.start(cx));
}

impl NoticesModel {
    /// Fetches from `source` instead of the notice server.
    pub fn set_source(&mut self, source: NoticeSource) {
        self.source = Some(source);
    }

    /// The notices to show at this start, newest first.
    pub fn unseen(&self) -> &[AppNotification] {
        &self.unseen
    }

    /// Whether the fetch of this start has ended.
    pub fn settled(&self) -> bool {
        self.settled
    }

    /// The published notices; none when the fetch failed.
    pub fn fetch(&mut self, cx: &mut Context<Self>) -> Task<Vec<AppNotification>> {
        let source = self.source.get_or_insert_with(NoticeSource::system).clone();
        // In an automated run nothing is sent off this machine.
        if let Err(err) = notification_destination_allowed(&source.url, e2e_mark_present()) {
            log::warn!("[notification] {err}");
            return Task::ready(Vec::new());
        }
        let fetch = self.services.spawn(async move {
            let now = pipette_time::now_ms();
            fetch_notifications(&*source.requester, &source.url, now).await
        });
        cx.background_spawn(async move {
            fetch.await.ok().and_then(|result| result.notifications).unwrap_or_default()
        })
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        if self.started {
            return;
        }
        self.started = true;
        let fetch = self.fetch(cx);
        cx.spawn(async move |this, cx| {
            let all = fetch.await;
            let _ = this.update(cx, |this, cx| {
                let seen = this.config.read(cx).text("lastNotificationSeen").map(str::to_owned);
                this.unseen = notices::unseen(&all, seen.as_deref());
                this.settled = true;
                cx.notify();
            });
        })
        .detach();
    }

    /// The user closed the notices of this start: they are not shown again.
    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        if let Some((key, value)) = notices::seen(&self.unseen) {
            self.config.update(cx, |config, cx| config.set(key, value, cx));
        }
        self.unseen.clear();
        cx.notify();
    }
}
