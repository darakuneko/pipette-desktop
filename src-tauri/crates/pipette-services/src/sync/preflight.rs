// SPDX-License-Identifier: GPL-2.0-or-later
//! The parts every sync entry point runs before it touches data
//! (`pipette_sync::preflight::Preflight`) on the app's Drive, and the
//! sync-format status of the update banner ([`Event::SyncFormatStatusChanged`]).
//! The status is checked at startup and whenever the sign-in changes.

use std::sync::{Arc, Weak};

use pipette_drive::DriveApi;
use pipette_drive::client::DriveClient;
use pipette_drive::http::{AccessTokenSource, HttpDrive, TokenFuture};
use pipette_drive::retry::SystemRetryEnv;
use pipette_google_auth::GoogleAuth;
use pipette_net::{HttpError, HttpRequest};
use pipette_sync::format::SyncFormatStatus;
use pipette_sync::preflight::{BoxFuture, Preflight, PreflightDeps, SignIn};
use pipette_typing_analytics::SyncRuntime;
use tokio::runtime::Handle;

use super::SyncSecrets;
use crate::e2e_run;
use crate::events::{Event, EventSink};

/// The access token of the signed-in account for the Drive requests.
struct GoogleTokens(Arc<GoogleAuth>);

impl AccessTokenSource for GoogleTokens {
    fn access_token(&self) -> TokenFuture<'_> {
        Box::pin(async move { Ok(self.0.access_token().await.map(|token| token.as_str().to_owned())) })
    }
}

struct GoogleSignIn(Arc<GoogleAuth>);

impl SignIn for GoogleSignIn {
    fn is_signed_in(&self) -> BoxFuture<'_, bool> {
        Box::pin(self.0.is_authenticated())
    }
}

/// The Drive of this build: the endpoints of `pipette_net::google_endpoints`,
/// or, when the environment makes them unusable (an e2e run without them
/// included), none: every request is refused and nothing falls back to the
/// real Drive.
pub fn system_drive(auth: &Arc<GoogleAuth>, user_agent: String) -> Arc<dyn DriveApi> {
    let tokens = GoogleTokens(Arc::clone(auth));
    match e2e_run::google_endpoints() {
        Ok(endpoints) => Arc::new(HttpDrive::for_endpoints(&endpoints, tokens, user_agent)),
        Err(_) => {
            let refuse = |_: HttpRequest| Err(HttpError::Refused("an unusable Drive endpoint".to_owned()));
            Arc::new(HttpDrive::new(refuse, tokens, "", ""))
        }
    }
}

/// Builds the preflight on `drive`, its status changes sent to `events` and
/// its caches forgotten whenever the sign-in changes, with a new check on
/// `runtime`. [`check_at_startup`] does the launch's check.
pub fn build(
    sync: &SyncSecrets,
    sync_runtime: SyncRuntime,
    drive: Arc<dyn DriveApi>,
    events: Arc<dyn EventSink>,
    runtime: Handle,
) -> Arc<Preflight> {
    let quitting = sync_runtime.clone();
    let preflight = Preflight::new(PreflightDeps {
        drive: DriveClient::new(drive, Arc::new(SystemRetryEnv::new(move || quitting.is_quitting()))),
        runtime: sync_runtime,
        passwords: sync.secrets.clone(),
        sign_in: Arc::new(GoogleSignIn(Arc::clone(&sync.auth))),
        auth_dir: sync.secrets.auth_dir().to_path_buf(),
        now_ms: Arc::new(|| u64::try_from(pipette_time::now_ms()).unwrap_or(0)),
    });
    preflight.set_sync_format_status_listener(move |status| {
        events.emit(Event::SyncFormatStatusChanged(status));
    });
    // What was learned about one account is not used for the next; its
    // Drive is checked afresh. This listener is the one place the
    // preflight's caches are forgotten on a sign-in or sign-out; it runs
    // inside the account switch (pipette_sync::account), before the switch
    // ends. Weak: the sign-in outlives nothing here.
    let weak: Weak<Preflight> = Arc::downgrade(&preflight);
    sync.auth.on_account_changed(move || {
        let Some(preflight) = weak.upgrade() else { return };
        preflight.forget_account();
        runtime.spawn(async move {
            refresh_if_signed_in(&preflight).await;
        });
    });
    preflight
}

/// Checks Drive's markers on `runtime`, without anything waiting for it.
pub fn check_at_startup(preflight: &Arc<Preflight>, runtime: &Handle) {
    let preflight = Arc::clone(preflight);
    runtime.spawn(async move {
        refresh_if_signed_in(&preflight).await;
    });
}

/// Checks Drive's markers when signed in. Never fails: `None` when signed
/// out, or when Drive cannot be listed and nothing was known before.
pub async fn refresh_if_signed_in(preflight: &Arc<Preflight>) -> Option<SyncFormatStatus> {
    if !preflight.is_signed_in().await {
        return None;
    }
    preflight.refresh_sync_format_status().await
}
