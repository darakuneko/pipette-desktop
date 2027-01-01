// SPDX-License-Identifier: GPL-2.0-or-later
//! The update window: a new version, with Update and the install's progress,
//! or the failure the last update left.
//!
//! The owner opens [`UpdateEvent::OpenReleasePage`]'s address, closes the
//! window on [`UpdateEvent::Close`] ("Not now") and
//! [`UpdateEvent::Skip`], writes the skipped version to the app's config
//! (`updateSkippedVersion`), and on [`UpdateEvent::Install`] installs, telling
//! the window where the install is ([`UpdateDialog::set_phase`]).

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, EventEmitter, IntoElement, Render, SharedString, TestSupportExt as _, Window, div, relative,
};

use crate::components::{
    Button, ButtonVariant, Modal, ModalBody, ModalHeader, ModalHeaderStyle, ModalHeight,
};
use crate::i18n::{Args, Translate as _};
use crate::metrics::{LINE_SM, MODAL_HEIGHT_80VH, MODAL_NOTIFY, RADIUS, TEXT_SM, space};
use crate::settings::link::link;
use crate::theme::ActivePalette as _;

/// The part of the window under its title, which scrolls once the window
/// would be higher than 80% of the app's window.
fn scrolling_body(id: &'static str, window: &Window) -> ModalBody {
    // The panel's padding and the title's row.
    let frame = space(24.).to_pixels(window.rem_size());
    ModalBody::new(id)
        .px(space(0.))
        .pb(space(0.))
        .max_h(window.viewport_size().height * MODAL_HEIGHT_80VH - frame)
}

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

/// What a check for updates found.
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
    /// Install this version.
    Install(String),
}

/// Where the install asked for in the window is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InstallPhase {
    #[default]
    Idle,
    /// The download, in bytes; `total` is `None` when the server gave no size.
    Installing {
        downloaded: u64,
        total: Option<u64>,
    },
    /// The app is quitting to install and start again.
    Restarting,
    Failed(UpdateError),
}

impl InstallPhase {
    /// Whether the install runs: the window then stays.
    pub fn busy(self) -> bool {
        matches!(self, Self::Installing { .. } | Self::Restarting)
    }
}

/// The share of `total` that is in, in percent, halves rounded up.
fn percent(downloaded: u64, total: u64) -> u64 {
    (downloaded.saturating_mul(200).saturating_add(total) / total.saturating_mul(2)).min(100)
}

/// `bytes` in MB of 1024 x 1024 bytes, with one decimal, halves rounded up.
fn megabytes(bytes: u64) -> String {
    let tenths = bytes.saturating_mul(10).saturating_add(512 * 1024) / (1024 * 1024);
    format!("{}.{}", tenths / 10, tenths % 10)
}

pub struct UpdateDialog {
    prompt: UpdatePrompt,
    /// "Skip this version" is offered by the startup check alone.
    can_skip: bool,
    phase: InstallPhase,
}

impl EventEmitter<UpdateEvent> for UpdateDialog {}

impl UpdateDialog {
    pub fn new(prompt: UpdatePrompt, can_skip: bool) -> Self {
        let phase = match &prompt {
            UpdatePrompt::Failed { code, .. } => InstallPhase::Failed(*code),
            UpdatePrompt::Available { .. } => InstallPhase::Idle,
        };
        Self { prompt, can_skip, phase }
    }

    pub fn set_phase(&mut self, phase: InstallPhase, cx: &mut Context<Self>) {
        if self.phase != phase {
            self.phase = phase;
            cx.notify();
        }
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
        let status = |id: &'static str, text: SharedString| {
            line(id, text, palette.content_secondary).into_any_element()
        };
        let progress = match self.phase {
            InstallPhase::Installing { downloaded, total } => {
                let percent = total.filter(|total| *total > 0).map(|total| percent(downloaded, total));
                let text = match percent {
                    Some(percent) => cx.t_args(
                        "update.downloadingPercent",
                        &Args::new().with("percent", percent.to_string()),
                    ),
                    None => cx.t_args("update.downloading", &Args::new().with("size", megabytes(downloaded))),
                };
                let filled = percent.unwrap_or(0) as f32 / 100.;
                let bar = div()
                    .id("update-modal-track")
                    .test_support()
                    .h(space(2.))
                    .w_full()
                    .overflow_hidden()
                    .rounded(RADIUS)
                    .bg(palette.surface_dim)
                    .child(
                        div()
                            .id("update-modal-bar")
                            .test_support()
                            .h_full()
                            .w(relative(filled))
                            .bg(palette.accent),
                    );
                Some(
                    div()
                        .flex()
                        .flex_col()
                        .w_full()
                        .gap(space(2.))
                        .child(status("update-modal-progress", text))
                        .child(bar)
                        .into_any_element(),
                )
            }
            InstallPhase::Restarting => Some(status("update-modal-restarting", cx.t("update.restarting"))),
            InstallPhase::Idle | InstallPhase::Failed(_) => None,
        };
        let error = match self.phase {
            InstallPhase::Failed(code) => {
                let path = match &self.prompt {
                    UpdatePrompt::Failed { backup_path, .. } => backup_path.as_deref(),
                    UpdatePrompt::Available { .. } => None,
                };
                let args = Args::new().with("path", path.unwrap_or_default());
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
            _ => None,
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
        let busy = self.phase.busy();
        let offered = matches!(self.prompt, UpdatePrompt::Available { .. }) && !busy;
        let actions = offered.then(|| {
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
                .child({
                    let version = version.clone();
                    let key = match self.phase {
                        InstallPhase::Failed(_) => "update.retry",
                        _ => "update.install",
                    };
                    Button::new("update-modal-install", cx.t(key)).variant(ButtonVariant::Primary).on_click(
                        cx.listener(move |_, _, _, cx| cx.emit(UpdateEvent::Install(version.clone()))),
                    )
                })
        });
        let entity = cx.entity();
        let close = move |_: &mut Window, cx: &mut App| {
            entity.update(cx, |this, cx| {
                if !this.phase.busy() {
                    cx.emit(UpdateEvent::Close);
                }
            });
        };
        let header_close = close.clone();
        Modal::new("update-modal", title.clone())
            .width(MODAL_NOTIFY)
            .height(ModalHeight::Content)
            .bg(palette.surface_alt)
            .p(space(6.))
            .child(
                ModalHeader::new(title, "update-modal-close", move |window, cx| header_close(window, cx))
                    .style(ModalHeaderStyle::Plain)
                    .closable(!busy),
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
                        .children(progress)
                        .children(error),
                ),
            )
            .children(actions)
            .on_close(close)
    }
}
