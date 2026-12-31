// SPDX-License-Identifier: GPL-2.0-or-later
//! The requests of the Data tab, made of the sync and password services. Each
//! gives the state it left before its answer. A password is read from the
//! request into memory that is zeroed, and is in no log or message.

use std::sync::Arc;

use gpui_kit::Context;
use pipette_app_config::Value;
use pipette_google_auth::{AuthError, BrowserOpener};
use pipette_services::Services;
use pipette_sync::account::AccountSwitchError;
use pipette_sync::execute::SyncExecutor;
use pipette_sync::preflight::PreflightError;
use pipette_sync::scope::SyncScope;
use pipette_sync_runtime::SyncDirection;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use zeroize::Zeroizing;

use super::{Status, SyncAnswered, SyncModel, read_change, read_status};
use crate::settings::sync::{
    AccountFailure, ChangeStatus, DriveLock, PasswordFailure, PasswordMode, Secret, StoredPassword,
    SyncAnswer, SyncRequest,
};

const DELETE_SKIPPED: &str = "sync.passwordChange.deleteSkipped";

/// Hands the address of the sign-in page to the main thread, which opens it.
struct Browser(UnboundedSender<String>);

impl BrowserOpener for Browser {
    fn open(&self, url: &str) -> Result<(), String> {
        self.0.send(url.to_owned()).map_err(|_| "the app is ending".to_owned())
    }
}

/// What a change action left.
struct Changed {
    failure: Option<String>,
    status: Status,
    change: (ChangeStatus, Option<Option<DriveLock>>),
}

async fn changed(services: Arc<Services>, failure: Option<String>) -> Changed {
    let status = read_status(Arc::clone(&services)).await;
    let change = read_change(services, true).await;
    Changed { failure, status, change }
}

/// The favorites down, then up.
async fn sync_favorites(executor: Arc<SyncExecutor>) {
    for direction in [SyncDirection::Download, SyncDirection::Upload] {
        match executor.execute_sync(direction, &SyncScope::Favorites).await {
            Ok(_) if direction == SyncDirection::Download => executor.hooks().start_polling_if_auto_sync(),
            Ok(_) => {}
            Err(err) => log::warn!("[sync] the sync asked for failed: {err}"),
        }
    }
}

fn password_failure(err: &PreflightError) -> PasswordFailure {
    let reason = match err {
        PreflightError::Credential(reason) => Some(reason.as_str().to_owned()),
        _ => None,
    };
    PasswordFailure { error: Some(err.to_string()), reason }
}

async fn save_password(
    services: &Services,
    mode: PasswordMode,
    password: Zeroizing<String>,
) -> Result<(), PasswordFailure> {
    match mode {
        PasswordMode::Idle => services.set_password(&password).await.map_err(|err| password_failure(&err)),
        PasswordMode::Reenter => {
            services.replace_password(&password).await.map_err(|err| password_failure(&err))
        }
        PasswordMode::Change => {
            if password.is_empty() {
                return Err(PasswordFailure { error: Some("Invalid password".to_owned()), reason: None });
            }
            services.password_change.start(&password).await.map_err(|err| PasswordFailure {
                error: Some(err.to_string()),
                reason: err.reason().map(str::to_owned),
            })
        }
    }
}

fn account_failure(err: &AccountSwitchError) -> AccountFailure {
    match err.reason() {
        Some(_) => AccountFailure::Busy,
        None => AccountFailure::Other(Some(err.to_string())),
    }
}

impl SyncModel {
    fn answer(&mut self, origin: u64, answer: SyncAnswer, cx: &mut Context<Self>) {
        cx.emit(SyncAnswered { origin, answer });
    }

    /// Runs `work` on the services' runtime and takes its outcome here.
    fn run<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        work: impl Future<Output = T> + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        let running = self.services.spawn(work);
        cx.spawn(async move |this, cx| match running.await {
            Ok(outcome) => {
                let _ = this.update(cx, |this, cx| done(this, outcome, cx));
            }
            Err(err) => log::error!("[sync] a request ended without an outcome: {err}"),
        })
        .detach();
    }

    /// Does `request` of the window `origin`.
    pub fn request(&mut self, origin: u64, request: SyncRequest, cx: &mut Context<Self>) {
        match request {
            SyncRequest::SignIn => self.sign_in(origin, cx),
            SyncRequest::SignOut => self.sign_out(origin, cx),
            SyncRequest::HubOff => self.set_config("hubEnabled", Value::Bool(false), cx),
            SyncRequest::CheckStrength { id, password } => self.rate(origin, id, &password, cx),
            SyncRequest::SavePassword { mode, password } => self.save(origin, mode, &password, cx),
            SyncRequest::RefreshPasswordStatus => self.refresh_status(cx),
            SyncRequest::RetryRemoteCheck => self.retry_remote_check(cx),
            SyncRequest::SetAutoSync(on) => self.set_config("autoSync", Value::Bool(on), cx),
            SyncRequest::SyncNow => {
                let work = sync_favorites(Arc::clone(&self.services.executor));
                self.run(cx, work, move |this, (), cx| this.answer(origin, SyncAnswer::Synced, cx));
            }
            SyncRequest::Resume => self.change_action(origin, ChangeAction::Resume, cx),
            SyncRequest::Revert => self.change_action(origin, ChangeAction::Revert, cx),
            SyncRequest::Abandon => self.change_action(origin, ChangeAction::Abandon, cx),
            SyncRequest::ReleaseLocks => self.change_action(origin, ChangeAction::Release, cx),
            SyncRequest::DeleteUndecryptable(id) => {
                self.change_action(origin, ChangeAction::Delete(id), cx);
            }
        }
    }

    fn sign_in(&mut self, origin: u64, cx: &mut Context<Self>) {
        let (sender, mut addresses) = unbounded_channel::<String>();
        cx.spawn(async move |_, cx| {
            while let Some(url) = addresses.recv().await {
                cx.update(|cx| cx.open_url(&url));
            }
        })
        .detach();
        let services = Arc::clone(&self.services);
        let work = async move {
            let result = services.sign_in(&Browser(sender)).await.map_err(|err| match &err {
                AuthError::Switch(refusal) => match refusal.downcast_ref::<AccountSwitchError>() {
                    Some(refusal) => account_failure(refusal),
                    None => AccountFailure::Other(Some(err.to_string())),
                },
                _ => AccountFailure::Other(Some(err.to_string())),
            });
            (result, read_status(services).await)
        };
        self.run(cx, work, move |this, (result, status), cx| {
            this.apply_status(status, cx);
            this.refresh_change(true, cx);
            this.answer(origin, SyncAnswer::SignedIn(result), cx);
        });
    }

    fn sign_out(&mut self, origin: u64, cx: &mut Context<Self>) {
        let services = Arc::clone(&self.services);
        let work = async move {
            let result = services.sign_out().await.map_err(|err| account_failure(&err));
            (result, read_status(services).await)
        };
        self.run(cx, work, move |this, (result, status), cx| {
            if result.is_ok() {
                this.forget_last_result();
            }
            this.apply_status(status, cx);
            this.refresh_change(true, cx);
            this.answer(origin, SyncAnswer::SignedOut(result), cx);
        });
    }

    fn rate(&mut self, origin: u64, id: u64, password: &Secret, cx: &mut Context<Self>) {
        let rating = self.services.rate_password(Zeroizing::new(password.expose().to_owned()));
        cx.spawn(async move |this, cx| {
            let Ok(strength) = rating.await else { return };
            let _ = this.update(cx, |this, cx| {
                this.answer(origin, SyncAnswer::Strength { id, strength }, cx);
            });
        })
        .detach();
    }

    fn save(&mut self, origin: u64, mode: PasswordMode, password: &Secret, cx: &mut Context<Self>) {
        let password = Zeroizing::new(password.expose().to_owned());
        let services = Arc::clone(&self.services);
        let work = async move {
            let result = save_password(&services, mode, password).await;
            let status = read_status(Arc::clone(&services)).await;
            let change = read_change(services, true).await;
            (result, status, change)
        };
        let ticket = self.change_ticket(true);
        self.run(cx, work, move |this, (result, mut status, change), cx| {
            // A saved password is readable, whatever a read of it just after
            // says.
            if result.is_ok() {
                status.password = StoredPassword::Readable;
            }
            this.apply_status(status, cx);
            this.apply_change(ticket, change, cx);
            this.answer(origin, SyncAnswer::PasswordSaved(result), cx);
        });
    }

    fn change_action(&mut self, origin: u64, action: ChangeAction, cx: &mut Context<Self>) {
        let services = Arc::clone(&self.services);
        let ticket = self.change_ticket(true);
        let work = async move {
            let change = &services.password_change;
            let failure = match action {
                ChangeAction::Resume => change.resume().await.err().map(|err| err.to_string()),
                ChangeAction::Revert => change.revert().await.err().map(|err| err.to_string()),
                ChangeAction::Abandon => change.abandon().await.err().map(|err| err.to_string()),
                ChangeAction::Release => change.release_locks().await.err().map(|err| err.to_string()),
                ChangeAction::Delete(id) => {
                    match change.delete_undecryptable(std::slice::from_ref(&id)).await {
                        // A file one of the passwords opens is left alone.
                        Ok(done) => done.skipped.contains(&id).then(|| DELETE_SKIPPED.to_owned()),
                        Err(err) => Some(err.to_string()),
                    }
                }
            };
            changed(services, failure).await
        };
        self.run(cx, work, move |this, done, cx| {
            this.apply_status(done.status, cx);
            this.apply_change(ticket, done.change, cx);
            this.answer(origin, SyncAnswer::ChangeDone(done.failure), cx);
        });
    }
}

enum ChangeAction {
    Resume,
    Revert,
    Abandon,
    Release,
    Delete(String),
}
