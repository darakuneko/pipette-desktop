// SPDX-License-Identifier: GPL-2.0-or-later
//! The Pipette Hub part of the Data tab.

use std::time::Duration;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Div, Entity, IntoElement, Subscription, Task, TestSupportExt as _, Window, div,
};

use super::super::sync::{SyncData, SyncRequest};
use super::parts::{callout, note, text_sm, with_text};
use super::{SettingsDialog, SettingsEvent};
use crate::components::{Button, ButtonVariant, TextInput};
use crate::i18n::Translate as _;
use crate::metrics::space;
use crate::theme::ActivePalette as _;

/// The longest display name, in UTF-16 units.
const NAME_LENGTH: usize = 50;
/// How long "saved" stays.
const SAVED: Duration = Duration::from_secs(2);

type Cx<'a> = Context<'a, SettingsDialog>;

/// The account on the Hub, as the app knows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HubData {
    pub display_name: Option<String>,
    /// The name of a new account is taken by another.
    pub conflict: bool,
    pub deactivated: bool,
}

/// What the Hub part asks of the window's owner; a name is answered with
/// [`SettingsDialog::hub_name_saved`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HubRequest {
    Enable,
    SaveName(String),
    ResolveConflict(String),
}

pub(super) struct HubForm {
    data: HubData,
    name: Entity<InputState>,
    _name_events: Subscription,
    saving: bool,
    saved: bool,
    /// The key of why the name could not be saved.
    error: Option<&'static str>,
    /// Disable waits to be confirmed.
    confirming: bool,
    /// The box is to show the current name again when next drawn.
    stale: bool,
    saved_timer: Option<Task<()>>,
}

impl HubForm {
    pub(super) fn new(window: &mut Window, cx: &mut Cx) -> Self {
        let name = cx.new(|cx| {
            InputState::new(window, cx).validate(|text, _| text.encode_utf16().count() <= NAME_LENGTH)
        });
        let events = cx.subscribe(&name, |this, _, event: &InputEvent, cx| match event {
            InputEvent::Change => {
                this.hub.saved = false;
                this.hub.error = None;
                cx.notify();
            }
            InputEvent::PressEnter { .. } => this.save_hub_name(cx),
            InputEvent::Focus | InputEvent::Blur => {}
        });
        Self {
            data: HubData::default(),
            name,
            _name_events: events,
            saving: false,
            saved: false,
            error: None,
            confirming: false,
            stale: false,
            saved_timer: None,
        }
    }

    /// Disable is asked again once Hub was turned on or off.
    pub(super) fn follow(&mut self, before: &SyncData, now: &SyncData) {
        if before.hub_enabled != now.hub_enabled {
            self.confirming = false;
        }
    }

    /// What was typed and said goes with the tab.
    pub(super) fn reset(&mut self) {
        self.saved = false;
        self.error = None;
        self.confirming = false;
        self.stale = true;
    }

    fn name_of_account(&self) -> String {
        self.data.display_name.clone().unwrap_or_default()
    }

    pub(super) fn refill(&mut self, window: &mut Window, cx: &mut App) {
        if std::mem::take(&mut self.stale) {
            let name = self.name_of_account();
            self.name.update(cx, |input, cx| input.set_value(name, window, cx));
        }
    }
}

impl SettingsDialog {
    pub fn set_hub(&mut self, data: HubData, window: &mut Window, cx: &mut Cx) {
        if self.hub.data == data {
            return;
        }
        self.hub.stale |= self.hub.data.display_name != data.display_name;
        self.hub.data = data;
        self.hub.refill(window, cx);
        cx.notify();
    }

    /// The owner's answer to a name sent to the Hub: why it failed, as the
    /// Hub's handlers say.
    pub fn hub_name_saved(&mut self, saved: &Result<(), String>, cx: &mut Cx) {
        self.hub.saving = false;
        match saved {
            Ok(()) => {
                self.hub.saved = true;
                self.hub.saved_timer = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(SAVED).await;
                    let _ = this.update(cx, |this, cx| {
                        this.hub.saved = false;
                        cx.notify();
                    });
                }));
            }
            Err(error) => {
                self.hub.error = Some(match error.as_str() {
                    "DISPLAY_NAME_CONFLICT" => "hub.displayNameTaken",
                    "RATE_LIMITED" => "hub.rateLimited",
                    _ => "hub.displayNameSaveFailed",
                });
            }
        }
        cx.notify();
    }

    /// The name in the box, when it may be sent.
    fn typed_name(&self, cx: &App) -> Option<String> {
        let value = self.hub.name.read(cx).value().to_string();
        // Over a conflict there is no current name to differ from.
        let current =
            if self.hub.data.conflict { "" } else { self.hub.data.display_name.as_deref().unwrap_or("") };
        let name = value.trim();
        (!self.hub.saving && value != current && !name.is_empty()).then(|| name.to_owned())
    }

    fn save_hub_name(&mut self, cx: &mut Cx) {
        let Some(name) = self.typed_name(cx) else { return };
        self.hub.saving = true;
        self.hub.saved = false;
        self.hub.error = None;
        let request = if self.hub.data.conflict {
            HubRequest::ResolveConflict(name)
        } else {
            HubRequest::SaveName(name)
        };
        cx.emit(SettingsEvent::Hub(request));
        cx.notify();
    }
}

/// Hub on: its state and Disable, with its question; off: Enable.
fn enable_row(this: &SettingsDialog, cx: &mut Cx) -> Div {
    let palette = cx.palette();
    let data = &this.props.sync;
    let requires = (!data.authenticated)
        .then(|| note("hub-requires-auth", cx.t("hub.requiresAuth"), palette.content_muted).mt(space(2.)));
    if !data.hub_enabled {
        let enable = Button::new("hub-enable-toggle", cx.t("hub.enable"))
            .variant(ButtonVariant::Primary)
            .w_full()
            .disabled(!data.authenticated)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::Hub(HubRequest::Enable))));
        return div().flex().flex_col().child(enable).children(requires);
    }
    // Without the Google sign-in nothing is connected, as the note below says.
    let status = data.authenticated.then(|| {
        with_text(text_sm().id("hub-enabled-status"), cx.t("hub.enabled"))
            .test_support()
            .text_color(palette.accent)
    });
    let actions: AnyElement = if this.hub.confirming {
        let confirm = Button::new("hub-disconnect-confirm", cx.t("hub.confirmDisconnect"))
            .variant(ButtonVariant::DangerOutline)
            .on_click(cx.listener(|this, _, _, cx| {
                this.hub.confirming = false;
                this.ask(Some(SyncRequest::HubOff), cx);
                cx.notify();
            }));
        let cancel = Button::new("hub-disconnect-cancel", cx.t("common.cancel")).on_click(cx.listener(
            |this, _, _, cx| {
                this.hub.confirming = false;
                cx.notify();
            },
        ));
        div().flex().items_center().gap(space(2.)).child(confirm).child(cancel).into_any_element()
    } else {
        Button::new("hub-enable-toggle", cx.t("hub.disable"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.hub.confirming = true;
                cx.notify();
            }))
            .into_any_element()
    };
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(space(2.))
                .child(div().children(status))
                .child(actions),
        )
        .children(requires)
}

fn name_field(this: &SettingsDialog, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let input = TextInput::new("hub-display-name-input", &this.hub.name, cx.t("hub.displayName"))
        .disabled(this.hub.saving);
    let save = Button::new(
        "hub-display-name-save",
        cx.t(if this.hub.saving { "common.saving" } else { "common.save" }),
    )
    .variant(ButtonVariant::Primary)
    .disabled(this.typed_name(cx).is_none())
    .on_click(cx.listener(|this, _, _, cx| this.save_hub_name(cx)));
    let named = !this.hub.data.conflict
        && this.hub.data.display_name.as_deref().is_some_and(|n| !n.trim().is_empty());
    let line = |id: &'static str, key: &str, color, cx: &App| note(id, cx.t(key), color).mt(space(1.));
    div()
        .flex()
        .flex_col()
        .child(
            text_sm()
                .mb(space(1.))
                .font_weight(gpui_kit::FontWeight::MEDIUM)
                .text_color(palette.content_secondary)
                .child(cx.t("hub.displayName")),
        )
        .child(
            note("hub-display-name-description", cx.t("hub.displayNameDescription"), palette.content_muted)
                .mb(space(2.)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(space(2.))
                .child(div().flex_1().min_w_0().child(input))
                .child(div().flex_shrink_0().child(save)),
        )
        .children(
            (!named && !this.hub.saved && this.hub.error.is_none())
                .then(|| line("hub-display-name-required", "hub.displayNameRequired", palette.warning, cx)),
        )
        .children(
            this.hub
                .saved
                .then(|| line("hub-display-name-saved", "hub.displayNameSaved", palette.accent, cx)),
        )
        .children(this.hub.error.map(|key| line("hub-display-name-error", key, palette.danger, cx)))
        .into_any_element()
}

/// The Hub part under its heading.
pub(super) fn view(this: &SettingsDialog, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let data = &this.props.sync;
    let (conflict, deactivated) = (this.hub.data.conflict, this.hub.data.deactivated);
    let warning = |id: &'static str, key: &str, color, cx: &App| {
        callout(id, color)
            .p(space(3.))
            .mb(space(4.))
            .child(text_sm().child(cx.t(key)))
            .test_support()
            .into_any_element()
    };
    let mut parts = div().flex().flex_col().child(enable_row(this, cx).mb(space(4.)));
    if deactivated && data.authenticated {
        parts = parts.child(warning(
            "hub-account-deactivated-warning",
            "hub.accountDeactivated",
            palette.danger,
            cx,
        ));
    }
    if conflict && data.authenticated {
        let told = warning("hub-auth-conflict-warning", "hub.authDisplayNameConflict", palette.warning, cx);
        parts = parts.child(told).child(name_field(this, cx));
    }
    if data.hub_enabled && data.authenticated && !conflict {
        parts = parts.child(name_field(this, cx));
    }
    parts.into_any_element()
}
