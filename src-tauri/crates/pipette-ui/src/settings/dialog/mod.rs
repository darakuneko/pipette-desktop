// SPDX-License-Identifier: GPL-2.0-or-later
//! The window: its state, its tabs and what its parts send.

mod about;
mod change;
mod data;
mod hub;
mod mcp;
mod notification;
mod parts;
mod password;
mod tools;

use std::time::Duration;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Entity, EventEmitter, IntoElement, Render, Subscription, Task, Window, div};

use self::hub::HubForm;
pub use self::hub::{HubData, HubRequest};
use super::model::{Features, McpInstall, McpStatus, ToolsConfig, Write, client_config, heal_layout};
use super::notices::{Notice, UpdateCheck, UpdateDialog, UpdateEvent, UpdatePrompt};
use super::sync::{SyncAnswer, SyncData, SyncForm, SyncRequest};
use crate::components::{
    Modal, ModalHeader, ModalHeight, NumberEvent, NumberState, TabBar, TabPanel, TabStyle, new_number_state,
};
use crate::i18n::Translate as _;
use crate::metrics::{MODAL_HEIGHT_90VH, MODAL_SETTINGS_MAX_HEIGHT, MODAL_XL};
use crate::theme::ActivePalette as _;

/// The Notification tab's notices.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notices {
    Loading,
    /// The newest ones ([`super::notices::recent`]); none when the fetch
    /// failed.
    Loaded(Vec<Notice>),
}

/// Where the About tab's check for updates is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum UpdateCheckState {
    #[default]
    Idle,
    Checking,
    Done(UpdateCheck),
}

/// How long the copy button says the snippet was copied.
const COPIED_FOR: Duration = Duration::from_millis(2000);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsTab {
    #[default]
    Tools,
    Data,
    Notification,
    About,
}

impl SettingsTab {
    const ALL: [(Self, &'static str, &'static str); 4] = [
        (Self::Tools, "tools", "settings.tabTools"),
        (Self::Data, "data", "settings.tabData"),
        (Self::Notification, "notification", "settings.tabNotification"),
        (Self::About, "about", "settings.tabAbout"),
    ];

    pub fn id(self) -> &'static str {
        Self::ALL.iter().find(|(tab, ..)| *tab == self).map_or("tools", |(_, id, _)| id)
    }
}

/// What the window shows.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingsProps {
    pub config: ToolsConfig,
    pub sync: SyncData,
    pub features: Features,
    /// The folder of the log files, once known.
    pub log_dir: Option<String>,
    /// The active language pack's name.
    pub language_name: String,
    /// The theme: `system`, `light`, `dark` or the id of a theme pack.
    pub theme: String,
    /// The active theme pack's name, for a pack theme.
    pub theme_pack_name: Option<String>,
    /// The keyboard layouts to choose from, as `(id, name)`: the installed
    /// Key Labels first, then the built-in ones.
    pub layouts: Vec<(String, String)>,
    /// The installed Key Labels have been read.
    pub layouts_known: bool,
    /// The MCP bridge's state, while the integration is on.
    pub mcp: Option<McpStatus>,
    pub notices: Notices,
    /// The app's version.
    pub app_version: String,
}

/// What the window asks of its owner.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingsEvent {
    Close,
    TabShown(SettingsTab),
    /// Write these to the app's config, in order.
    Set(Vec<Write>),
    OpenLanguagePacks,
    OpenKeyLabels,
    OpenThemePacks,
    InstallMcpCommand,
    Sync(SyncRequest),
    Hub(HubRequest),
    /// Answered with [`SettingsDialog::update_checked`].
    CheckForUpdate,
    /// Open this address in the browser.
    OpenExternal(String),
}

pub struct SettingsDialog {
    props: SettingsProps,
    tab: SettingsTab,
    form: SyncForm,
    hub: HubForm,
    password: Entity<InputState>,
    password_events: Subscription,
    zoom: Entity<NumberState>,
    _zoom_events: Subscription,
    install: McpInstall,
    copied: bool,
    copy_timer: Option<Task<()>>,
    /// The orphaned default layout already asked to be reset.
    healed: Option<String>,
    update_check: UpdateCheckState,
    /// The update window opened from the About tab.
    update_window: Option<(Entity<UpdateDialog>, Subscription)>,
}

impl EventEmitter<SettingsEvent> for SettingsDialog {}

fn password_input(
    window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) -> (Entity<InputState>, Subscription) {
    let placeholder = cx.t("sync.passwordPlaceholder");
    let input = cx.new(|cx| InputState::new(window, cx).masked(true).placeholder(placeholder));
    let events = cx.subscribe_in(&input, window, |this, input, event: &InputEvent, _, cx| {
        if matches!(event, InputEvent::Change) {
            let value = input.read(cx).value();
            let request = this.form.type_password(&value);
            this.ask(request, cx);
            cx.notify();
        }
    });
    (input, events)
}

impl SettingsDialog {
    pub fn new(props: SettingsProps, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (password, password_events) = password_input(window, cx);
        let range =
            pipette_app_config::DEFAULTS.zoom_min as i64..=pipette_app_config::DEFAULTS.zoom_max as i64;
        let zoom = new_number_state(window, cx, props.config.zoom_factor as i64, range);
        zoom.update(cx, |zoom, _| zoom.read_by(super::model::read_zoom));
        let zoom_events = cx.subscribe(&zoom, |_, _, event: &NumberEvent, cx| {
            if let NumberEvent::Commit(value) = *event {
                cx.emit(SettingsEvent::Set(vec![("zoomFactor", (value as f64).into())]));
            }
        });
        let hub = HubForm::new(window, cx);
        let this = Self {
            hub,
            props,
            tab: SettingsTab::default(),
            form: SyncForm::default(),
            password,
            password_events,
            zoom,
            _zoom_events: zoom_events,
            install: McpInstall::Idle,
            copied: false,
            copy_timer: None,
            healed: None,
            update_check: UpdateCheckState::Idle,
            update_window: None,
        };
        // Once the owner listens.
        cx.defer_in(window, |this, _, cx| this.heal(cx));
        this
    }

    pub fn tab(&self) -> SettingsTab {
        self.tab
    }

    pub fn show_tab(&mut self, tab: SettingsTab, cx: &mut Context<Self>) {
        if self.tab == tab {
            return;
        }
        // What a tab's parts keep is gone once another tab shows.
        self.reset_mcp();
        self.hub.reset();
        self.update_check = UpdateCheckState::Idle;
        self.update_window = None;
        self.tab = tab;
        cx.emit(SettingsEvent::TabShown(tab));
        cx.notify();
    }

    pub fn set_props(&mut self, props: SettingsProps, window: &mut Window, cx: &mut Context<Self>) {
        let before = std::mem::replace(&mut self.props, props);
        self.form.follow(&before.sync, &self.props.sync);
        self.hub.follow(&before.sync, &self.props.sync);
        if before.config.zoom_factor != self.props.config.zoom_factor {
            let value = self.props.config.zoom_factor as i64;
            self.zoom.update(cx, |zoom, cx| zoom.set_value(value, window, cx));
        }
        if !self.props.config.mcp_enabled {
            self.reset_mcp();
        } else if self.snippet_of(&before) != self.snippet_of(&self.props) {
            self.forget_copy();
        }
        self.heal(cx);
        self.follow_password(window, cx);
        cx.notify();
    }

    /// The owner's answer to a [`SettingsEvent::Sync`] request.
    pub fn answer(&mut self, answer: SyncAnswer, window: &mut Window, cx: &mut Context<Self>) {
        for request in self.form.answer(answer, &self.props.sync) {
            self.ask(Some(request), cx);
        }
        self.follow_password(window, cx);
        cx.notify();
    }

    /// The outcome of [`SettingsEvent::InstallMcpCommand`]: the installed
    /// path, or why it failed.
    pub fn mcp_installed(&mut self, result: Result<String, String>, cx: &mut Context<Self>) {
        if self.install != McpInstall::Installing {
            return;
        }
        self.install = match result {
            Ok(path) => McpInstall::Installed(path),
            Err(error) => McpInstall::Failed(error),
        };
        self.forget_copy();
        cx.notify();
    }

    /// The outcome of [`SettingsEvent::CheckForUpdate`].
    pub fn update_checked(&mut self, result: UpdateCheck, cx: &mut Context<Self>) {
        if self.update_check != UpdateCheckState::Checking {
            return;
        }
        self.update_check = UpdateCheckState::Done(result);
        cx.notify();
    }

    fn open_update(&mut self, cx: &mut Context<Self>) {
        let UpdateCheckState::Done(UpdateCheck::Available { version, current_version, release_url, .. }) =
            &self.update_check
        else {
            return;
        };
        let prompt = UpdatePrompt::Available {
            version: version.clone(),
            current_version: current_version.clone(),
            release_url: release_url.clone(),
        };
        let window = cx.new(|_| UpdateDialog::new(prompt, false));
        let events = cx.subscribe(&window, |this, _, event: &UpdateEvent, cx| match event {
            UpdateEvent::OpenReleasePage(url) => cx.emit(SettingsEvent::OpenExternal(url.clone())),
            UpdateEvent::Close | UpdateEvent::Skip(_) => {
                this.update_window = None;
                cx.notify();
            }
        });
        self.update_window = Some((window, events));
        cx.notify();
    }

    fn ask(&mut self, request: Option<SyncRequest>, cx: &mut Context<Self>) {
        if let Some(request) = request {
            cx.emit(SettingsEvent::Sync(request));
            cx.notify();
        }
    }

    /// Empties the password field once the form dropped the password. A new
    /// field, so that the old text is not one undo away.
    fn follow_password(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.form.password().is_empty() && !self.password.read(cx).value().is_empty() {
            (self.password, self.password_events) = password_input(window, cx);
        }
    }

    fn heal(&mut self, cx: &mut Context<Self>) {
        let layout = &self.props.config.default_layout;
        match heal_layout(layout, &self.props.layouts, self.props.layouts_known) {
            Some(write) if self.healed.as_ref() != Some(layout) => {
                self.healed = Some(layout.clone());
                cx.emit(SettingsEvent::Set(vec![write]));
            }
            Some(_) => {}
            None => self.healed = None,
        }
    }

    fn snippet_of(&self, props: &SettingsProps) -> Option<String> {
        props.mcp.as_ref().and_then(|status| client_config(status, &self.install))
    }

    fn forget_copy(&mut self) {
        self.copied = false;
        self.copy_timer = None;
    }

    fn reset_mcp(&mut self) {
        self.install = McpInstall::Idle;
        self.forget_copy();
    }

    fn set_config(&mut self, writes: Vec<Write>, cx: &mut Context<Self>) {
        cx.emit(SettingsEvent::Set(writes));
    }

    /// A click that edits the form and sends what it asks.
    fn form_click(
        cx: &mut Context<Self>,
        run: impl Fn(&mut SyncForm, &SyncData) -> Option<SyncRequest> + 'static,
    ) -> impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static {
        cx.listener(move |this, _, window, cx| {
            let request = run(&mut this.form, &this.props.sync);
            this.ask(request, cx);
            this.follow_password(window, cx);
            cx.notify();
        })
    }
}

impl Render for SettingsDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.hub.refill(window, cx);
        let busy = self.form.busy;
        let title = cx.t("settings.title");
        let entity = cx.entity();
        let close = move |_: &mut Window, cx: &mut App| {
            entity.update(cx, |_, cx| cx.emit(SettingsEvent::Close));
        };
        let body = match self.tab {
            SettingsTab::Tools => tools::view(self, window, cx),
            SettingsTab::Data => data::view(self, window, cx),
            SettingsTab::Notification => notification::view(self, cx),
            SettingsTab::About => about::view(self, window, cx),
        };
        let label = SettingsTab::ALL
            .iter()
            .find(|(tab, ..)| *tab == self.tab)
            .map_or_else(Default::default, |(_, _, key)| cx.t(key));
        let shown = cx.entity();
        let mut tabs =
            TabBar::new("settings", self.tab.id()).style(TabStyle::Modal).on_change(move |id, _, cx| {
                if let Some((tab, ..)) = SettingsTab::ALL.iter().find(|(_, have, _)| *have == id.as_ref()) {
                    let tab = *tab;
                    shown.update(cx, |this, cx| this.show_tab(tab, cx));
                }
            });
        for (_, id, key) in SettingsTab::ALL {
            tabs = tabs.tab(id, cx.t(key));
        }
        let header_close = close.clone();
        let mut modal = Modal::new("settings-modal", title.clone())
            .width(MODAL_XL)
            .wide()
            .height(ModalHeight::AtMost(MODAL_SETTINGS_MAX_HEIGHT, MODAL_HEIGHT_90VH))
            .bg(cx.palette().surface_alt)
            .child(
                ModalHeader::new(title, "settings-close", move |window, cx| header_close(window, cx))
                    .closable(!busy),
            )
            .child(tabs)
            .child(TabPanel::new("settings-panel", self.tab.id(), label).child(body));
        // While something runs the window stays.
        if busy {
            modal = modal.ignore_backdrop();
        } else {
            modal = modal.on_close(close);
        }
        // Both are drawn over the window, each on its own layer.
        div().child(modal).children(self.update_window.as_ref().map(|(window, _)| window.clone()))
    }
}
