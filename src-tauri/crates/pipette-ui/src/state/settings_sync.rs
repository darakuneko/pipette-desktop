// SPDX-License-Identifier: GPL-2.0-or-later
//! The account and the sync as the Settings and Data windows show them
//! (useSync.ts, use-password-change-status.ts).
//!
//! It belongs to no window: what was asked of the services goes on when the
//! window closes, and how it ended is in the state the next window reads.
//! Nothing is read from the key store until a window asks ([`SyncModel::open`])
//! or a request needs it.

pub(crate) mod dates;
mod requests;

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{App, AppContext as _, Context, Entity, EventEmitter, Global, Subscription, Task};
use pipette_app_config::Value;
use pipette_secret_store::{SecretFailure, SecretKind};
use pipette_services::Services;
use pipette_services::events::Event;
use pipette_sync::password::change::PasswordChangeStatus;
use pipette_sync::password::state::{ChangeStep as ServiceStep, ChangeTarget};
use pipette_sync_runtime::{SyncProgress, SyncStatus};

use super::{ConfigModel, app_state, data_model};
use crate::settings::sync::{
    ChangeStatus, ChangeStep, DriveLock, LastResult, Progress, StoredPassword, SyncAnswer, SyncData,
    SyncState,
};

/// How long a finished sync's progress stays.
const PROGRESS_SHOWN_FOR: Duration = Duration::from_millis(3000);
/// The tries of the look-up of Drive's password check.
const CHECK_TRIES: u32 = 3;
const CHECK_RETRY_AFTER: Duration = Duration::from_millis(2000);
const PASSWORD_CHANGE_MESSAGES: &str = "sync.passwordChange.";

/// The answer to the request the window `origin` made.
pub struct SyncAnswered {
    pub origin: u64,
    pub answer: SyncAnswer,
}

/// What is read of the account and the stored password.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Status {
    authenticated: bool,
    password: StoredPassword,
    pending: bool,
}

pub(crate) async fn read_status(services: Arc<Services>) -> Status {
    let authenticated = services.secrets.auth.is_authenticated().await;
    let password = match services.secrets.secrets.retrieve(SecretKind::SyncPassword).await {
        Ok(_) => StoredPassword::Readable,
        Err(SecretFailure::NoPasswordFile) => StoredPassword::NoPasswordFile,
        Err(SecretFailure::DecryptFailed) => StoredPassword::DecryptFailed,
        Err(SecretFailure::KeystoreUnavailable) => StoredPassword::KeystoreUnavailable,
    };
    Status { authenticated, password, pending: services.pending.has_pending_changes() }
}

fn step_of(step: ServiceStep) -> ChangeStep {
    match step {
        ServiceStep::Locking => ChangeStep::Locking,
        ServiceStep::Reencrypting => ChangeStep::Reencrypting,
        ServiceStep::Committing => ChangeStep::Committing,
        ServiceStep::Cleanup => ChangeStep::Cleanup,
    }
}

/// The unfinished change of this machine, and when there is none, the lock a
/// change left on Drive.
pub(crate) async fn read_change(
    services: Arc<Services>,
    with_lock: bool,
) -> (ChangeStatus, Option<Option<DriveLock>>) {
    let status = match services.password_change.status().await {
        PasswordChangeStatus::None => ChangeStatus::None,
        PasswordChangeStatus::Invalid => ChangeStatus::Invalid,
        PasswordChangeStatus::KeysUnavailable { target, step, .. } => {
            ChangeStatus::KeysUnavailable { to_new: target == ChangeTarget::New, step: step_of(step) }
        }
        PasswordChangeStatus::InProgress { target, step, lock_lost, undecryptable, .. } => {
            ChangeStatus::InProgress {
                to_new: target == ChangeTarget::New,
                step: step_of(step),
                lock_lost,
                undecryptable: undecryptable
                    .unwrap_or_default()
                    .into_iter()
                    .map(|file| (file.id, file.name))
                    .collect(),
            }
        }
    };
    // A change of this machine hides any lock.
    if status != ChangeStatus::None {
        return (status, Some(None));
    }
    if !with_lock {
        return (status, None);
    }
    let lock = if services.secrets.auth.is_authenticated().await {
        // A Drive that cannot be reached is reported by the sync itself.
        services.password_change.lock_status().await.ok().flatten().map(|lock| DriveLock {
            started_at: lock.started_at.map(|at| dates::seconds(&at)),
            own_machine: lock.own_machine,
        })
    } else {
        None
    };
    (status, Some(lock))
}

struct Held(Entity<SyncModel>);

impl Global for Held {}

pub struct SyncModel {
    pub(super) services: Arc<Services>,
    pub(super) config: Entity<ConfigModel>,
    /// What the services said; the values that follow from it and from the
    /// app's config are filled in by [`SyncModel::data`].
    pub(super) known: SyncData,
    pending: bool,
    progress_status: Option<SyncStatus>,
    last_status: Option<SyncStatus>,
    /// Counts the progress events and results.
    events: u64,
    /// The account and the password have been read.
    pub(super) loaded: bool,
    /// Goes up when the signed-in account may have changed, so that what was
    /// asked for the earlier one is dropped.
    account: u64,
    change_reads: u64,
    lock_reads: u64,
    clear_progress: Option<Task<()>>,
    /// The update banner was closed, until the next start.
    banner_closed: bool,
    _config: Subscription,
}

impl EventEmitter<SyncAnswered> for SyncModel {}

/// The one [`SyncModel`] of the app.
pub fn model(cx: &mut App) -> Entity<SyncModel> {
    if let Some(held) = cx.try_global::<Held>() {
        return held.0.clone();
    }
    let state = app_state(cx);
    let services = Arc::clone(&state.backend().services);
    let config = state.config.clone();
    let model = cx.new(|cx| {
        let observe = cx.observe(&config, |_, _, cx| cx.notify());
        let format = services.preflight.cached_sync_format_status();
        let known = SyncData {
            format_update_required: format.is_some_and(|status| status.update_required),
            ..SyncData::default()
        };
        SyncModel {
            pending: services.pending.has_pending_changes(),
            services,
            config: config.clone(),
            known,
            progress_status: None,
            last_status: None,
            events: 0,
            loaded: false,
            account: 0,
            change_reads: 0,
            lock_reads: 0,
            clear_progress: None,
            banner_closed: false,
            _config: observe,
        }
    });
    cx.set_global(Held(model.clone()));
    model
}

/// The model, if anything has asked for it.
pub fn existing(cx: &App) -> Option<Entity<SyncModel>> {
    cx.try_global::<Held>().map(|held| held.0.clone())
}

/// Reads the account and fetches the notices, as a launch of the app does.
pub fn start_at_launch(cx: &mut App) {
    model(cx).update(cx, |sync, cx| sync.open(cx));
    super::settings_notices::fetch_at_startup(cx);
}

/// What the services told on their own.
pub(super) fn service_event(event: &Event, cx: &mut App) {
    data_model::service_event(event, cx);
    match event {
        Event::SyncPendingStatus(pending) => {
            let pending = *pending;
            model(cx).update(cx, |this, cx| {
                this.pending = pending;
                cx.notify();
            });
        }
        Event::SyncProgress(progress) => model(cx).update(cx, |this, cx| this.progressed(progress, cx)),
        Event::SyncFormatStatusChanged(status) => {
            let required = status.is_some_and(|status| status.update_required);
            model(cx).update(cx, |this, cx| {
                this.known.format_update_required = required;
                cx.notify();
                // The banner is drawn by views that do not watch this model.
                cx.refresh_windows();
            });
        }
        Event::SyncUnitApplied { .. } | Event::I18nPackChanged | Event::ThemePackChanged => {}
    }
}

fn shown_state(status: SyncStatus) -> SyncState {
    match status {
        SyncStatus::Idle => SyncState::None,
        SyncStatus::Syncing => SyncState::Syncing,
        SyncStatus::Error => SyncState::Error,
        SyncStatus::Success => SyncState::Synced,
        SyncStatus::Partial => SyncState::Partial,
    }
}

impl SyncModel {
    /// The account, the sync and the password change as they are now.
    pub fn data(&self, cx: &App) -> SyncData {
        let config = self.config.read(cx);
        let mut data = self.known.clone();
        data.auto_sync = config.flag("autoSync");
        data.hub_enabled = config.flag("hubEnabled");
        let has_password = data.password == StoredPassword::Readable;
        data.state = match self.progress_status {
            Some(status) if status != SyncStatus::Idle => shown_state(status),
            _ if !data.authenticated || !has_password => SyncState::None,
            _ if data.auto_sync && self.pending => SyncState::Pending,
            _ => self.last_status.map_or(SyncState::None, shown_state),
        };
        data.readiness = if !data.authenticated {
            Some("unauthenticated")
        } else {
            match data.password {
                StoredPassword::NoPasswordFile => Some("noPasswordFile"),
                StoredPassword::DecryptFailed => Some("decryptFailed"),
                StoredPassword::KeystoreUnavailable => Some("keystoreUnavailable"),
                StoredPassword::Readable => data.unavailable.then_some("remoteCheckFailed"),
            }
        };
        data
    }

    pub fn banner_shown(&self) -> bool {
        self.known.format_update_required && !self.banner_closed
    }

    pub fn dismiss_banner(&mut self, cx: &mut Context<Self>) {
        self.banner_closed = true;
        cx.notify();
        cx.refresh_windows();
    }

    /// The account and the password have been read at least once.
    pub fn loaded(&self) -> bool {
        self.loaded
    }

    /// A window that shows the sync opened: reads the account, the password
    /// and the password change again.
    pub fn open(&mut self, cx: &mut Context<Self>) {
        self.refresh_status(cx);
        self.refresh_change(true, cx);
    }

    pub(super) fn apply_status(&mut self, status: Status, cx: &mut Context<Self>) {
        let was = self.known.authenticated;
        // The session downloads for a keyboard only while the sync can run.
        if !self.loaded || was != status.authenticated || self.known.password != status.password {
            app_state(cx).backend().refresh_sync_readiness();
        }
        self.loaded = true;
        self.known.authenticated = status.authenticated;
        self.known.password = status.password;
        self.pending = status.pending;
        if was != status.authenticated {
            self.account += 1;
            self.known.has_remote_password = None;
            self.known.unavailable = false;
            self.known.checking_remote = false;
            if !status.authenticated {
                self.known.lock = None;
            }
        }
        self.check_remote(cx);
        cx.notify();
    }

    pub(super) fn refresh_status(&mut self, cx: &mut Context<Self>) {
        let read = self.services.spawn(read_status(Arc::clone(&self.services)));
        cx.spawn(async move |this, cx| {
            let Ok(status) = read.await else { return };
            let _ = this.update(cx, |this, cx| this.apply_status(status, cx));
        })
        .detach();
    }

    /// Looks for Drive's password check, unless it is known, being looked up
    /// or could not be looked up.
    pub(super) fn check_remote(&mut self, cx: &mut Context<Self>) {
        let known = &self.known;
        if !known.authenticated
            || known.has_remote_password.is_some()
            || known.unavailable
            || known.checking_remote
        {
            return;
        }
        self.known.checking_remote = true;
        let account = self.account;
        let preflight = Arc::clone(&self.services.preflight);
        let check = self.services.spawn(async move {
            for attempt in 1..=CHECK_TRIES {
                match preflight.password_check_exists().await {
                    Ok(exists) => return Some(exists),
                    Err(err) => log::warn!("[sync] the password check could not be looked up: {err}"),
                }
                if attempt < CHECK_TRIES {
                    tokio::time::sleep(CHECK_RETRY_AFTER).await;
                }
            }
            None
        });
        cx.spawn(async move |this, cx| {
            let found = check.await.ok().flatten();
            let _ = this.update(cx, |this, cx| {
                if this.account != account {
                    return;
                }
                this.known.checking_remote = false;
                this.known.has_remote_password = found;
                this.known.unavailable = found.is_none();
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn retry_remote_check(&mut self, cx: &mut Context<Self>) {
        self.known.has_remote_password = None;
        self.known.unavailable = false;
        self.check_remote(cx);
        cx.notify();
    }

    /// Takes what [`read_change`] read, unless a later read was started.
    pub(super) fn apply_change(
        &mut self,
        ticket: (u64, u64),
        read: (ChangeStatus, Option<Option<DriveLock>>),
        cx: &mut Context<Self>,
    ) {
        let (status, lock) = read;
        if ticket.0 != self.change_reads {
            return;
        }
        self.known.change = status;
        if let Some(lock) = lock
            && ticket.1 == self.lock_reads
        {
            self.known.lock = lock;
        }
        cx.notify();
    }

    /// The numbers of a new read of the change.
    pub(super) fn change_ticket(&mut self, with_lock: bool) -> (u64, u64) {
        self.change_reads += 1;
        if with_lock {
            self.lock_reads += 1;
        }
        (self.change_reads, self.lock_reads)
    }

    pub(super) fn refresh_change(&mut self, with_lock: bool, cx: &mut Context<Self>) {
        let ticket = self.change_ticket(with_lock);
        let read = self.services.spawn(read_change(Arc::clone(&self.services), with_lock));
        cx.spawn(async move |this, cx| {
            let Ok(read) = read.await else { return };
            let _ = this.update(cx, |this, cx| this.apply_change(ticket, read, cx));
        })
        .detach();
    }

    fn progressed(&mut self, progress: &SyncProgress, cx: &mut Context<Self>) {
        self.events += 1;
        self.clear_progress = None;
        self.progress_status = Some(progress.status);
        self.known.progress = Some(Progress {
            seq: self.events,
            message: progress.message.clone(),
            sync_unit: progress.sync_unit.clone(),
            current: progress.current,
            total: progress.total,
        });
        if progress.status == SyncStatus::Syncing {
            self.known.unavailable = false;
        }
        // The services read the stored password for every pass, so one that
        // succeeds means it can be read again.
        if progress.status == SyncStatus::Success
            && self.loaded
            && self.known.password != StoredPassword::Readable
        {
            self.refresh_status(cx);
        }
        let ended = matches!(progress.status, SyncStatus::Error | SyncStatus::Success | SyncStatus::Partial);
        if ended {
            // A report without a unit ends the whole pass.
            if progress.sync_unit.is_none() {
                self.last_status = Some(progress.status);
                self.known.last_result = Some(LastResult {
                    seq: self.events,
                    message: progress.message.clone(),
                    failed_units: progress.failed_units.clone().unwrap_or_default(),
                    time: dates::seconds_of(pipette_time::now_ms()),
                });
                if self.loaded {
                    self.refresh_change(true, cx);
                }
            }
            self.clear_progress = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(PROGRESS_SHOWN_FOR).await;
                let _ = this.update(cx, |this, cx| {
                    this.progress_status = None;
                    this.known.progress = None;
                    cx.notify();
                });
            }));
        }
        let change =
            progress.message.as_deref().is_some_and(|message| message.starts_with(PASSWORD_CHANGE_MESSAGES));
        if change && self.loaded {
            self.refresh_change(false, cx);
        }
        cx.notify();
    }

    /// Drops the last result, as a sign-out does.
    pub(super) fn forget_last_result(&mut self) {
        self.known.last_result = None;
        self.last_status = None;
    }

    /// The app's settings were reset, which signed the account out.
    pub fn reset_after_app_settings(&mut self, cx: &mut Context<Self>) {
        self.forget_last_result();
        self.open(cx);
    }

    /// Writes a value of the app's config.
    pub(super) fn set_config(&mut self, key: &str, value: Value, cx: &mut Context<Self>) {
        self.config.update(cx, |config, cx| config.set(key, value, cx));
    }
}
