// SPDX-License-Identifier: GPL-2.0-or-later
//! The Cloud Sync: its secrets (the Google tokens and the sync password,
//! which never reach the user interface) and sign-in here, and one module
//! per part built on them.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use pipette_google_auth::{AuthConfig, AuthTiming, GoogleAuth, HUB_TEST_ACCOUNT_ENV, hub_test_account};
use pipette_net::{HttpError, HttpRequest, HttpRequester, Limits};
use pipette_secret_store::{KEYSTORE_SERVICE, Keystore, SecretStore};
use pipette_sync::account::AccountSwitcher;
use pipette_sync_pending::PendingStore;
use pipette_typing_analytics::SyncRuntime;
use tokio::runtime::Handle;

use crate::e2e_run;

pub mod account;
pub mod passes;
pub mod password_change;
pub mod password_strength;
pub mod preflight;
pub mod reset;

/// The secret store and the Google sign-in of the sync. Cheap to clone; the
/// clones share both.
#[derive(Clone)]
pub struct SyncSecrets {
    pub secrets: Arc<SecretStore>,
    pub auth: Arc<GoogleAuth>,
}

impl SyncSecrets {
    /// The secrets of `user_data` kept with `keystore`, and the sign-in of
    /// `config`.
    pub fn new(user_data: &Path, keystore: Arc<dyn Keystore>, config: AuthConfig) -> Self {
        let secrets = Arc::new(SecretStore::new(user_data, keystore));
        let auth = Arc::new(GoogleAuth::new(config, Arc::clone(&secrets)));
        Self { secrets, auth }
    }
}

/// The key store of this build: the OS key store, or in builds with the
/// development tools whatever `PIPETTE_DEV_KEYSTORE` picks.
pub fn system_keystore(user_data: &Path) -> Arc<dyn Keystore> {
    #[cfg(feature = "dev-tools")]
    {
        pipette_secret_store::dev_keystore_from_env(user_data, KEYSTORE_SERVICE)
    }
    #[cfg(not(feature = "dev-tools"))]
    {
        let _ = user_data;
        Arc::new(pipette_secret_store::OsKeystore::new(KEYSTORE_SERVICE))
    }
}

/// The sign-in on the Google endpoints of this build. Endpoints the
/// environment makes unusable (a development build with an incomplete or
/// non-loopback set of endpoint variables, or an e2e run without them) leave
/// no endpoint to go to: every token request is refused, and nothing falls
/// back to the real Google.
pub fn system_auth_config(user_agent: String) -> AuthConfig {
    match e2e_run::google_endpoints() {
        Ok(endpoints) => {
            let http = Arc::new(endpoints.client(Limits::DEFAULT, user_agent));
            auth_config(endpoints.auth, endpoints.token, http)
        }
        Err(err) => {
            log::error!("[sync] the Google endpoints are unusable; the sync stays off: {err}");
            let refuse = |_: HttpRequest| Err(HttpError::Refused("an unusable Google endpoint".to_owned()));
            auth_config(String::new(), String::new(), Arc::new(refuse))
        }
    }
}

/// The sign-in's configuration with the system clock and the Hub test
/// account of the environment.
pub fn auth_config(
    auth_endpoint: String,
    token_endpoint: String,
    http: Arc<dyn HttpRequester>,
) -> AuthConfig {
    AuthConfig {
        auth_endpoint,
        token_endpoint,
        http,
        timing: AuthTiming::default(),
        now_ms: Arc::new(pipette_time::now_ms),
        hub_test_account: Arc::new(|| {
            let base = pipette_net::hub_api_base(cfg!(feature = "dev-tools"));
            hub_test_account(std::env::var(HUB_TEST_ACCOUNT_ENV).ok(), &base)
        }),
    }
}

/// Hands the pending units restored at startup to the account the stored
/// tokens belong to: units left while signed out go to it, and another
/// account's are held; a sign-in or sign-out meanwhile hands them over
/// itself.
pub struct PendingAdoption {
    switcher: AccountSwitcher<GoogleAuth>,
    changes: Arc<AtomicU64>,
}

impl PendingAdoption {
    /// Starts counting the account changes; [`Self::start`] does the
    /// handover.
    pub fn new(sync_runtime: SyncRuntime, pending: PendingStore, auth: &Arc<GoogleAuth>) -> Self {
        let changes = Arc::new(AtomicU64::new(0));
        let bump = Arc::clone(&changes);
        auth.on_account_changed(move || {
            bump.fetch_add(1, Ordering::SeqCst);
        });
        let switcher = AccountSwitcher::new(sync_runtime, pending, Arc::clone(auth));
        Self { switcher, changes }
    }

    /// Hands the units over on `runtime`, without anything waiting for it.
    pub fn start(self, runtime: &Handle) {
        let Self { switcher, changes } = self;
        runtime.spawn(async move { switcher.adopt_pending_at_startup(&changes).await });
    }
}
