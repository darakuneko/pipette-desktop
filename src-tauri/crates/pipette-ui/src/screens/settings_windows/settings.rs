// SPDX-License-Identifier: GPL-2.0-or-later
//! The Settings window's owner: gives it the app's config, the sync state and
//! the notices, and passes on what it asks (the work of SettingsModal.tsx's
//! caller).

use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Entity, EventEmitter, IntoElement, Render, Subscription, Task, Window};

use super::{Closed, next_origin};
use crate::i18n::Translate as _;
use crate::screens;
use crate::settings::model::{Features, ToolsConfig};
use crate::settings::notices;
use crate::settings::{
    HubData, HubRequest, Notices, SettingsDialog, SettingsEvent, SettingsProps, SettingsTab,
};
use crate::state::hub::{self, HubModel, NameSaved};
use crate::state::mcp::mcp_model;
use crate::state::settings_sync::{self, SyncAnswered, SyncModel, dates};
use crate::state::{APP_VERSION, BUILTIN_LANGUAGE, app_state, settings_notices, updates};

/// The app's language when no pack is chosen.
const ENGLISH: &str = "English";
const THEMES: [&str; 3] = ["system", "light", "dark"];
const PACK_PREFIX: &str = "pack:";

/// What this build has of the settings.
const FEATURES: Features = Features { mcp: true, pack_windows: true, update_check: true };

pub(in crate::screens) struct SettingsHost {
    origin: u64,
    dialog: Entity<SettingsDialog>,
    sync: Entity<SyncModel>,
    hub: Entity<HubModel>,
    notices: Notices,
    /// The notices have been asked for.
    fetched: bool,
    /// Reads the MCP bridge's state while the window is open.
    _mcp_status: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<Closed> for SettingsHost {}

fn props(sync: &Entity<SyncModel>, notices: Notices, cx: &App) -> SettingsProps {
    let state = app_state(cx);
    let config = state.config.read(cx);
    let tools = ToolsConfig::read_with(|key| config.value(key));
    let language = config.text("language").unwrap_or(BUILTIN_LANGUAGE);
    let appearance = state.appearance.read(cx);
    let language_name = appearance.languages().iter().find(|choice| choice.value == language);
    let stored_theme = config.text("theme").unwrap_or("system");
    let (theme, theme_pack_name) = match stored_theme.strip_prefix(PACK_PREFIX) {
        Some(id) => {
            let pack = appearance.themes().iter().find(|choice| choice.value == stored_theme);
            // Over a list that cannot be used, the theme in effect is named.
            let shown = || appearance.theme_problem().exists().then(|| cx.t("theme.system").to_string());
            (id.to_owned(), pack.map(|choice| choice.name.clone()).or_else(shown))
        }
        None if THEMES.contains(&stored_theme) => (stored_theme.to_owned(), None),
        None => ("system".to_owned(), None),
    };
    let layouts = state.labels.read(cx).choices();
    SettingsProps {
        config: tools,
        sync: sync.read(cx).data(cx),
        features: FEATURES,
        log_dir: Some(state.backend().user_data().join("logs").display().to_string()),
        language_name: language_name.map_or_else(|| ENGLISH.to_owned(), |choice| choice.name.clone()),
        theme,
        theme_pack_name,
        layouts: layouts.iter().map(|choice| (choice.id.clone(), choice.name.clone())).collect(),
        layouts_known: true,
        mcp: mcp_model(cx).and_then(|m| m.read(cx).status().map(screens::mcp::settings_status)),
        notices,
        app_version: APP_VERSION.to_owned(),
    }
}

/// What the Data tab shows of the Hub account.
fn account(hub: &Entity<HubModel>, cx: &App) -> HubData {
    let hub = hub.read(cx);
    HubData {
        display_name: hub.display_name().map(str::to_owned),
        conflict: hub.conflict(),
        deactivated: hub.deactivated(),
    }
}

impl SettingsHost {
    pub(in crate::screens) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let sync = settings_sync::model(cx);
        sync.update(cx, |sync, cx| sync.open(cx));
        let initial = props(&sync, Notices::Loading, cx);
        let dialog = cx.new(|cx| SettingsDialog::new(initial, window, cx));
        let hub = hub::model(cx);
        let state = app_state(cx);
        let (config, appearance, labels) =
            (state.config.clone(), state.appearance.clone(), state.labels.clone());
        let mcp = mcp_model(cx);
        let mcp_status = mcp.as_ref().map(|mcp| mcp.update(cx, |mcp, cx| mcp.watch_status(cx)));
        let mut subscriptions = vec![
            cx.subscribe_in(&dialog, window, Self::asked),
            cx.observe_in(&hub, window, |this, _, window, cx| this.give(window, cx)),
            cx.subscribe(&hub, |this: &mut Self, _, saved: &NameSaved, cx| {
                this.dialog.update(cx, |dialog, cx| dialog.hub_name_saved(&saved.0, cx));
            }),
            cx.subscribe_in(&sync, window, |this, _, answered: &SyncAnswered, window, cx| {
                if answered.origin == this.origin {
                    // The state first, then the answer.
                    this.give(window, cx);
                    let answer = answered.answer.clone();
                    this.dialog.update(cx, |dialog, cx| dialog.answer(answer, window, cx));
                }
            }),
            cx.observe_in(&sync, window, |this, _, window, cx| this.give(window, cx)),
            cx.observe_in(&config, window, |this, _, window, cx| this.give(window, cx)),
            cx.observe_in(&appearance, window, |this, _, window, cx| this.give(window, cx)),
            cx.observe_in(&labels, window, |this, _, window, cx| this.give(window, cx)),
        ];
        subscriptions
            .extend(mcp.map(|mcp| cx.observe_in(&mcp, window, |this, _, window, cx| this.give(window, cx))));
        let account = account(&hub, cx);
        dialog.update(cx, |dialog, cx| dialog.set_hub(account, window, cx));
        Self {
            origin: next_origin(),
            dialog,
            sync,
            hub,
            notices: Notices::Loading,
            fetched: false,
            _mcp_status: mcp_status,
            _subscriptions: subscriptions,
        }
    }

    fn give(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let props = props(&self.sync, self.notices.clone(), cx);
        let account = account(&self.hub, cx);
        self.dialog.update(cx, |dialog, cx| {
            dialog.set_props(props, window, cx);
            dialog.set_hub(account, window, cx);
        });
    }

    fn fetch_notices(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.fetched {
            return;
        }
        self.fetched = true;
        let fetch = settings_notices::model(cx).update(cx, |model, cx| model.fetch(cx));
        cx.spawn_in(window, async move |this, cx| {
            let all = fetch.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.notices = Notices::Loaded(notices::shown(&notices::recent(&all), dates::day));
                this.give(window, cx);
            });
        })
        .detach();
    }

    fn asked(
        &mut self,
        _: &Entity<SettingsDialog>,
        event: &SettingsEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            SettingsEvent::Close => cx.emit(Closed),
            SettingsEvent::TabShown(SettingsTab::Notification) => self.fetch_notices(window, cx),
            SettingsEvent::TabShown(SettingsTab::Data) => {
                self.sync.update(cx, |sync, cx| sync.open(cx));
            }
            SettingsEvent::TabShown(_) => {}
            SettingsEvent::Set(writes) => {
                let config = app_state(cx).config.clone();
                for (key, value) in writes {
                    config.update(cx, |config, cx| config.set(key, value.clone(), cx));
                }
            }
            SettingsEvent::OpenLanguagePacks => screens::open_language_packs(window, cx),
            SettingsEvent::OpenKeyLabels => screens::open_key_labels(window, cx),
            SettingsEvent::OpenThemePacks => screens::open_theme_packs(window, cx),
            SettingsEvent::InstallMcpCommand => screens::mcp::install(self.dialog.clone(), cx),
            SettingsEvent::Sync(request) => {
                let (origin, request) = (self.origin, request.clone());
                self.sync.update(cx, |sync, cx| sync.request(origin, request, cx));
            }
            SettingsEvent::Hub(HubRequest::Enable) => {
                let config = app_state(cx).config.clone();
                config.update(cx, |config, cx| config.set("hubEnabled", true.into(), cx));
            }
            SettingsEvent::Hub(HubRequest::SaveName(name)) => {
                self.hub.update(cx, |hub, cx| hub.save_name(name, cx));
            }
            SettingsEvent::Hub(HubRequest::ResolveConflict(name)) => {
                self.hub.update(cx, |hub, cx| hub.resolve_conflict(name, cx));
            }
            SettingsEvent::CheckForUpdate => {
                let check = updates::model(cx).update(cx, |updates, cx| updates.check(cx));
                let dialog = self.dialog.clone();
                cx.spawn(async move |_, cx| {
                    let result = check.await;
                    dialog.update(cx, |dialog, cx| dialog.update_checked(result, cx));
                })
                .detach();
            }
            SettingsEvent::ShowUpdate(prompt) => {
                let prompt = prompt.clone();
                updates::model(cx).update(cx, |updates, cx| updates.show(prompt, false, cx));
            }
            SettingsEvent::OpenExternal(url) => cx.open_url(url),
        }
    }
}

impl Render for SettingsHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.dialog.clone()
    }
}
