// SPDX-License-Identifier: GPL-2.0-or-later
//! The in-app update of the running app (useUpdateCheck.ts,
//! AboutUpdateCheck.tsx and updater.rs): the check at the start, the check of
//! the About tab, the update window's state, and the install through the
//! quit sequence.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::{App, AppContext as _, Context, Entity, Global, Subscription, Task};
use pipette_services::Services;
use pipette_services::e2e_run::e2e_mark_present;
use pipette_update::install::{AfterInstall, check_replaceable, install_and_record};
use pipette_update::{
    Running, Setup, Update, UpdateErrorCode, Updater, Verified, release_page_url, should_offer, take_failure,
};
use semver::Version;
use tokio::sync::mpsc::unbounded_channel;

use super::settings_notices::{self, NoticesModel};
use super::{APP_VERSION, ConfigModel, app_state, is_quitting, lifecycle};
use crate::settings::notices::{InstallPhase, UpdateCheck, UpdateError, UpdatePrompt};

/// How long after the window is on screen, and the startup notices are done,
/// the update is checked, so the check does not compete with the start.
pub const STARTUP_DELAY: Duration = Duration::from_secs(3);

/// How often the download's progress is passed on at most.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

/// The config key of the version the user chose to skip at startup.
const SKIPPED_KEY: &str = "updateSkippedVersion";

/// The install step: [`install_and_record`], or a test's own.
pub type Install = Arc<dyn Fn(&Setup, &Verified, &std::path::Path) -> AfterInstall + Send + Sync>;

/// Whether the program can be replaced: [`check_replaceable`], or a test's
/// own.
pub type Check = Arc<dyn Fn(&Setup) -> Result<(), pipette_update::UpdateError> + Send + Sync>;

/// What the update window is to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub prompt: UpdatePrompt,
    /// "Skip this version" is offered by the check of the start alone.
    pub can_skip: bool,
    /// Its own for each window that was asked for.
    pub number: u64,
}

/// What runs: one check or one install at a time.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Activity {
    Idle,
    Checking,
    Applying,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Start {
    NotAsked,
    /// Waits for the startup notices to be done and closed.
    Waiting,
    Begun,
}

struct Held(Entity<UpdatesModel>);

impl Global for Held {}

pub struct UpdatesModel {
    services: Arc<Services>,
    config: Entity<ConfigModel>,
    notices: Entity<NoticesModel>,
    user_data: PathBuf,
    /// How this process updates itself, or why not; settled on first use.
    setup: Option<Result<Setup, String>>,
    install: Install,
    check: Check,
    /// What the last check found.
    found: Option<Update>,
    activity: Activity,
    shown: Option<Shown>,
    phase: InstallPhase,
    windows: u64,
    start: Start,
    _notices: Subscription,
}

/// The one [`UpdatesModel`] of the app.
pub fn model(cx: &mut App) -> Entity<UpdatesModel> {
    if let Some(held) = cx.try_global::<Held>() {
        return held.0.clone();
    }
    let notices = settings_notices::model(cx);
    let state = app_state(cx);
    let backend = state.backend();
    let (services, config) = (Arc::clone(&backend.services), state.config.clone());
    let user_data = backend.user_data().to_path_buf();
    let model = cx.new(|cx| UpdatesModel {
        services,
        config,
        user_data,
        setup: None,
        install: Arc::new(install_and_record),
        check: Arc::new(check_replaceable),
        found: None,
        activity: Activity::Idle,
        shown: None,
        phase: InstallPhase::Idle,
        windows: 0,
        start: Start::NotAsked,
        _notices: cx.observe(&notices, |this: &mut UpdatesModel, _, cx| this.begin_when_ready(cx)),
        notices,
    });
    cx.set_global(Held(model.clone()));
    model
}

fn current_version() -> Result<Version, String> {
    Version::parse(APP_VERSION).map_err(|err| format!("the version {APP_VERSION:?} is not one: {err}"))
}

fn error_of(code: UpdateErrorCode) -> UpdateError {
    match code {
        UpdateErrorCode::Network => UpdateError::Network,
        UpdateErrorCode::Signature => UpdateError::Signature,
        UpdateErrorCode::Permission => UpdateError::Permission,
        UpdateErrorCode::Cancelled => UpdateError::Cancelled,
        UpdateErrorCode::Busy => UpdateError::Busy,
        UpdateErrorCode::PreviousAppNotRestored => UpdateError::PreviousAppNotRestored,
        UpdateErrorCode::Unknown => UpdateError::Unknown,
    }
}

impl UpdatesModel {
    /// Takes `setup` instead of what this process and its environment say.
    pub fn set_setup(&mut self, setup: Setup) {
        self.setup = Some(Ok(setup));
    }

    /// Asks `check` whether the program can be replaced.
    pub fn set_check(&mut self, check: Check) {
        self.check = check;
    }

    /// Installs with `install` instead of replacing the running program.
    pub fn set_install(&mut self, install: Install) {
        self.install = install;
    }

    pub fn shown(&self) -> Option<&Shown> {
        self.shown.as_ref()
    }

    pub fn phase(&self) -> InstallPhase {
        self.phase
    }

    fn setup(&mut self) -> Result<Setup, String> {
        self.setup
            .get_or_insert_with(|| {
                let version = current_version()?;
                let setup = Setup::resolve(&Running {
                    version: &version,
                    distributed: crate::data_dir::distributed_build(),
                    e2e_mark: e2e_mark_present(),
                });
                match &setup {
                    Ok(setup) => log::info!("[update] enabled; manifest {}", setup.manifest),
                    Err(reason) => log::info!("[update] disabled: {reason}"),
                }
                setup
            })
            .clone()
    }

    fn updater(&mut self) -> Result<Updater, String> {
        let setup = self.setup()?;
        Ok(Updater::new(&setup, current_version()?, &format!("Pipette/{APP_VERSION}")))
    }

    /// Checks for an update once per start, when a window is on screen: see
    /// [`STARTUP_DELAY`]. A failure the last update left is shown instead.
    pub fn check_at_start(&mut self, cx: &mut Context<Self>) {
        if self.start == Start::NotAsked {
            self.start = Start::Waiting;
            self.begin_when_ready(cx);
        }
    }

    fn begin_when_ready(&mut self, cx: &mut Context<Self>) {
        let notices = self.notices.read(cx);
        // The two windows never show together.
        if self.start != Start::Waiting || !notices.settled() || !notices.unseen().is_empty() {
            return;
        }
        self.start = Start::Begun;
        let delay = cx.background_executor().timer(STARTUP_DELAY);
        cx.spawn(async move |this, cx| {
            delay.await;
            let Ok(user_data) = this.read_with(cx, |this, _| this.user_data.clone()) else { return };
            let failure = cx.background_spawn(async move { take_failure(&user_data) }).await;
            if let Some(failure) = failure {
                let prompt = UpdatePrompt::Failed {
                    release_url: failure.release_url,
                    version: failure.version,
                    code: error_of(failure.code),
                    backup_path: failure.backup_path,
                };
                let _ = this.update(cx, |this, cx| this.show(prompt, false, cx));
                return;
            }
            let Ok(check) = this.update(cx, |this, cx| this.check(cx)) else { return };
            // A failed check shows nothing: the About tab's check tells it.
            if let UpdateCheck::Available { version, current_version, release_url, skipped: false } =
                check.await
            {
                let prompt = UpdatePrompt::Available { version, current_version, release_url };
                let _ = this.update(cx, |this, cx| this.show(prompt, true, cx));
            }
        })
        .detach();
    }

    /// Asks the manifest for a newer version.
    pub fn check(&mut self, cx: &mut Context<Self>) -> Task<UpdateCheck> {
        let updater = match self.updater() {
            Ok(updater) => updater,
            Err(_) => return Task::ready(UpdateCheck::Disabled),
        };
        if self.activity != Activity::Idle {
            return Task::ready(UpdateCheck::Failed(UpdateError::Busy));
        }
        self.activity = Activity::Checking;
        let job = self.services.spawn(async move { updater.check().await });
        cx.spawn(async move |this, cx| {
            let answer = job.await;
            this.update(cx, |this, cx| this.checked(answer, cx))
                .unwrap_or(UpdateCheck::Failed(UpdateError::Unknown))
        })
    }

    fn checked<E: std::fmt::Display>(
        &mut self,
        answer: Result<Result<Option<Update>, pipette_update::UpdateError>, E>,
        cx: &mut Context<Self>,
    ) -> UpdateCheck {
        self.activity = Activity::Idle;
        match answer {
            Ok(Ok(Some(update))) => {
                let version = update.version.clone();
                let current_version = update.current_version.clone();
                let skipped = !should_offer(&version, self.config.read(cx).text(SKIPPED_KEY));
                log::info!("[update] {version} is available (running {current_version}, skipped: {skipped})");
                self.found = Some(update);
                let release_url = release_page_url(&version);
                UpdateCheck::Available { version, current_version, release_url, skipped }
            }
            Ok(Ok(None)) => {
                self.found = None;
                UpdateCheck::UpToDate
            }
            Ok(Err(err)) => {
                log::warn!("[update] check failed: {err}");
                UpdateCheck::Failed(error_of(err.code()))
            }
            Err(err) => {
                log::error!("[update] the check did not finish: {err}");
                UpdateCheck::Failed(UpdateError::Unknown)
            }
        }
    }

    /// Opens the update window, unless an install runs.
    pub fn show(&mut self, prompt: UpdatePrompt, can_skip: bool, cx: &mut Context<Self>) {
        if self.phase.busy() {
            return;
        }
        self.phase = match &prompt {
            UpdatePrompt::Failed { code, .. } => InstallPhase::Failed(*code),
            UpdatePrompt::Available { .. } => InstallPhase::Idle,
        };
        self.windows += 1;
        self.shown = Some(Shown { prompt, can_skip, number: self.windows });
        cx.notify();
    }

    /// "Not now", or closing the failure.
    pub fn close(&mut self, cx: &mut Context<Self>) {
        if self.phase.busy() {
            return;
        }
        self.shown = None;
        self.phase = InstallPhase::Idle;
        cx.notify();
    }

    /// "Skip this version": the check of the start no longer offers exactly
    /// it.
    pub fn skip(&mut self, version: &str, cx: &mut Context<Self>) {
        let value = version.into();
        self.config.update(cx, |config, cx| config.set(SKIPPED_KEY, value, cx));
        self.close(cx);
    }

    fn set_phase(&mut self, phase: InstallPhase, cx: &mut Context<Self>) {
        self.phase = phase;
        cx.notify();
    }

    fn failed(&mut self, error: UpdateError, cx: &mut Context<Self>) {
        self.activity = Activity::Idle;
        self.set_phase(InstallPhase::Failed(error), cx);
    }

    /// Downloads and verifies the version the last check found, when it is
    /// `version`, and installs it after the quit sequence. Where the program
    /// cannot be replaced nothing is downloaded and the app stays.
    pub fn install(&mut self, version: &str, cx: &mut Context<Self>) {
        if self.activity != Activity::Idle {
            return self.set_phase(InstallPhase::Failed(UpdateError::Busy), cx);
        }
        let found = self.found.clone().filter(|update| update.version == version);
        let (Some(update), Ok(setup), Ok(updater)) = (found, self.setup(), self.updater()) else {
            return self.failed(UpdateError::Unknown, cx);
        };
        if is_quitting(cx) {
            log::warn!("[update] the app started quitting; the update is not applied");
            return self.failed(UpdateError::Cancelled, cx);
        }
        self.activity = Activity::Applying;
        self.set_phase(InstallPhase::Installing { downloaded: 0, total: None }, cx);
        log::info!("[update] downloading {version}");
        let (progress, mut told) = unbounded_channel();
        let (check, checked) = (Arc::clone(&self.check), setup.clone());
        let job = self.services.spawn(async move {
            check(&checked)?;
            let mut last: Option<Instant> = None;
            let mut pass_on = move |received: u64, total: Option<u64>| {
                let done = total.is_some_and(|total| received >= total);
                if done || last.is_none_or(|last| last.elapsed() >= PROGRESS_INTERVAL) {
                    last = Some(Instant::now());
                    // The receiver is gone only once the app is ending.
                    let _ = progress.send((received, total));
                }
            };
            updater.download(&update, &mut pass_on).await
        });
        cx.spawn(async move |this, cx| {
            while let Some((downloaded, total)) = told.recv().await {
                let phase = InstallPhase::Installing { downloaded, total };
                if this.update(cx, |this, cx| this.set_phase(phase, cx)).is_err() {
                    return;
                }
            }
            let downloaded = job.await;
            let _ = this.update(cx, |this, cx| match downloaded {
                Ok(Ok(verified)) => this.apply(setup, verified, cx),
                Ok(Err(err)) => {
                    log::warn!("[update] the update was not fetched: {err}");
                    this.failed(error_of(err.code()), cx);
                }
                Err(err) => {
                    log::error!("[update] the download did not finish: {err}");
                    this.failed(UpdateError::Unknown, cx);
                }
            });
        })
        .detach();
    }

    /// Quits, then installs `verified` and starts the new program or ends.
    fn apply(&mut self, setup: Setup, verified: Verified, cx: &mut Context<Self>) {
        log::info!("[update] {} downloaded and verified", verified.version());
        let install = Arc::clone(&self.install);
        let user_data = self.user_data.clone();
        let quitting = lifecycle::quit_for_update(cx, move |cx| {
            if let AfterInstall::Relaunch(relaunch) = install(&setup, &verified, &user_data) {
                // The new program must not hand over to this one.
                lifecycle::release_before_relaunch(cx);
                if let Err(err) = relaunch.spawn() {
                    log::error!("[update] failed to start {} again: {err}", relaunch.program.display());
                }
            }
        });
        if quitting {
            self.set_phase(InstallPhase::Restarting, cx);
        } else {
            log::warn!("[update] the app is already quitting; it will not start again on its own");
            self.failed(UpdateError::Cancelled, cx);
        }
    }
}
