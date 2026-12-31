// SPDX-License-Identifier: GPL-2.0-or-later
//! The update window (UpdateAvailableModal.tsx): a new version, or the
//! failure the last update left. This app has no updater, so Update is shown
//! disabled; a new version is got from its release page.
//!
//! The owner opens [`UpdateEvent::OpenReleasePage`]'s address, closes the
//! window on [`UpdateEvent::Close`] ("Not now") and
//! [`UpdateEvent::Skip`], and writes the skipped version to the app's config
//! (`updateSkippedVersion`).

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, EventEmitter, IntoElement, Render, SharedString, TestSupportExt as _, Window, div,
};

use super::scrolling_body;
use crate::components::{Button, ButtonVariant, Modal, ModalHeader, ModalHeaderStyle, ModalHeight};
use crate::i18n::{Args, Translate as _};
use crate::metrics::{LINE_SM, MODAL_NOTIFY, TEXT_SM, space};
use crate::settings::link::link;
use crate::theme::ActivePalette as _;

/// Why an update failed (`UpdateErrorCode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateError {
    Network,
    Signature,
    Permission,
    Cancelled,
    Busy,
    PreviousAppNotRestored,
    Unknown,
}

impl UpdateError {
    pub const fn key(self) -> &'static str {
        match self {
            Self::Network => "update.error.network",
            Self::Signature => "update.error.signature",
            Self::Permission => "update.error.permission",
            Self::Cancelled => "update.error.cancelled",
            Self::Busy => "update.error.busy",
            Self::PreviousAppNotRestored => "update.error.previousAppNotRestored",
            Self::Unknown => "update.error.unknown",
        }
    }
}

/// What a check for updates found (`UpdateCheckResult`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateCheck {
    /// This copy does not update itself.
    Disabled,
    UpToDate,
    Available {
        version: String,
        current_version: String,
        release_url: String,
        /// The user chose to skip this version at startup.
        skipped: bool,
    },
    Failed(UpdateError),
}

/// What the window is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdatePrompt {
    Available {
        version: String,
        current_version: String,
        release_url: String,
    },
    /// The install of the last update failed.
    Failed {
        version: String,
        code: UpdateError,
        release_url: String,
        /// Where the previous app was kept.
        backup_path: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateEvent {
    Close,
    /// Do not offer this version at startup again.
    Skip(String),
    OpenReleasePage(String),
}

pub struct UpdateDialog {
    prompt: UpdatePrompt,
    /// "Skip this version" is offered by the startup check alone.
    can_skip: bool,
}

impl EventEmitter<UpdateEvent> for UpdateDialog {}

impl UpdateDialog {
    pub fn new(prompt: UpdatePrompt, can_skip: bool) -> Self {
        Self { prompt, can_skip }
    }
}

impl Render for UpdateDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let (version, release_url) = match &self.prompt {
            UpdatePrompt::Available { version, release_url, .. }
            | UpdatePrompt::Failed { version, release_url, .. } => (version.clone(), release_url.clone()),
        };
        let title = cx.t(match self.prompt {
            UpdatePrompt::Available { .. } => "update.title",
            UpdatePrompt::Failed { .. } => "update.failedTitle",
        });
        let line = |id: &'static str, text: SharedString, color| {
            div()
                .id(id)
                .role(gpui_kit::Role::Label)
                .aria_label(text.clone())
                .test_support()
                .text_color(color)
                .child(text)
        };
        let message = match &self.prompt {
            UpdatePrompt::Available { version, current_version, .. } => {
                let args = Args::new()
                    .with("version", version.as_str())
                    .with("currentVersion", current_version.as_str());
                Some(line("update-modal-message", cx.t_args("update.message", &args), palette.content))
            }
            UpdatePrompt::Failed { .. } => None,
        };
        let error = match &self.prompt {
            UpdatePrompt::Failed { code, backup_path, .. } => {
                let args = Args::new().with("path", backup_path.as_deref().unwrap_or_default());
                Some(
                    div()
                        .flex()
                        .flex_col()
                        .gap(space(1.))
                        .child(line("update-modal-error", cx.t_args(code.key(), &args), palette.danger))
                        .child(line(
                            "update-modal-error-hint",
                            cx.t("update.errorHint"),
                            palette.content_secondary,
                        )),
                )
            }
            UpdatePrompt::Available { .. } => None,
        };
        let page = link(
            "update-modal-release-link",
            cx.t_args("update.releasePage", &Args::new().with("version", version.as_str())),
            Box::new(
                cx.listener(move |_, _, _, cx| cx.emit(UpdateEvent::OpenReleasePage(release_url.clone()))),
            ),
            window,
            cx,
        );
        let actions = matches!(self.prompt, UpdatePrompt::Available { .. }).then(|| {
            let skip = self.can_skip.then(|| {
                let version = version.clone();
                Button::new("update-modal-skip", cx.t("update.skip"))
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(UpdateEvent::Skip(version.clone()))))
            });
            div()
                .flex()
                .flex_wrap()
                .justify_end()
                .gap(space(2.))
                .mt(space(6.))
                .children(skip)
                .child(
                    Button::new("update-modal-later", cx.t("update.later"))
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(UpdateEvent::Close))),
                )
                .child(
                    Button::new("update-modal-install", cx.t("update.install"))
                        .variant(ButtonVariant::Primary)
                        .disabled(true),
                )
        });
        let entity = cx.entity();
        let close = move |_: &mut Window, cx: &mut App| {
            entity.update(cx, |_, cx| cx.emit(UpdateEvent::Close));
        };
        let header_close = close.clone();
        Modal::new("update-modal", title.clone())
            .width(MODAL_NOTIFY)
            .height(ModalHeight::Content)
            .bg(palette.surface_alt)
            .p(space(6.))
            .child(
                ModalHeader::new(title, "update-modal-close", move |window, cx| header_close(window, cx))
                    .style(ModalHeaderStyle::Plain),
            )
            .child(
                scrolling_body("update-modal-body", window).child(
                    div()
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap(space(3.))
                        .text_size(TEXT_SM)
                        .line_height(LINE_SM)
                        .children(message)
                        .child(page)
                        .children(error),
                ),
            )
            .children(actions)
            .on_close(close)
    }
}
