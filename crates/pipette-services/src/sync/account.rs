// SPDX-License-Identifier: GPL-2.0-or-later
//! The sign-in, the sign-out and the password of the sync as whole steps:
//! each makes its change and then tells the automatic triggers what it means
//! for them. A user interface goes through these, not through the parts.

use std::sync::Arc;

use pipette_google_auth::{AuthError, BrowserOpener, GoogleAuth};
use pipette_sync::account::{AccountSwitchError, AccountSwitcher};
use pipette_sync::preflight::{Preflight, PreflightError};
use pipette_sync::triggers::SyncTriggers;
use pipette_sync_pending::PendingStore;

/// What the account steps work on. Cheap to clone; the clones share it. The
/// methods are polled inside [`ServicesDeps::runtime`](crate::ServicesDeps).
#[derive(Clone)]
pub struct SyncAccount {
    auth: Arc<GoogleAuth>,
    preflight: Arc<Preflight>,
    pending: PendingStore,
    triggers: Arc<SyncTriggers>,
}

impl SyncAccount {
    pub fn new(
        auth: Arc<GoogleAuth>,
        preflight: Arc<Preflight>,
        pending: PendingStore,
        triggers: Arc<SyncTriggers>,
    ) -> Self {
        Self { auth, preflight, pending, triggers }
    }

    fn switcher(&self) -> AccountSwitcher<GoogleAuth> {
        AccountSwitcher::new(self.preflight.runtime().clone(), self.pending.clone(), Arc::clone(&self.auth))
    }

    /// Signs in through `browser`. The new tokens are stored holding the sync
    /// lock, once running sync work has ended (refused as busy when it has
    /// not within the wait), and the previous account's caches are
    /// forgotten. Changes kept while signed out, and those this account left
    /// unsent, go to it; another account's changes are held. Refused at once
    /// when the build has no usable Google endpoints. Once signed in, the
    /// pending changes are scheduled and polling starts when auto sync is on.
    pub async fn sign_in(&self, browser: &dyn BrowserOpener) -> Result<(), AuthError> {
        self.auth.sign_in(browser, &self.switcher()).await?;
        self.triggers.credentials_ready();
        Ok(())
    }

    /// Signs out. This account's unsent changes are held for its next
    /// sign-in; its caches are forgotten once the tokens are gone, and
    /// polling stops. Refused while the sync password is being changed; a
    /// refused sign-out keeps the account signed in, so polling keeps
    /// running.
    pub async fn sign_out(&self) -> Result<(), AccountSwitchError> {
        self.switcher().sign_out_keeping_pending().await?;
        self.triggers.signed_out();
        Ok(())
    }

    /// Sets the first sync password: stored once it opens the password-check
    /// on Drive, which is created (after the sync-format marker) when Drive
    /// has none. Once stored, the pending changes are scheduled and polling
    /// starts when auto sync is on.
    pub async fn set_password(&self, password: &str) -> Result<(), PreflightError> {
        self.preflight.set_password_and_validate(password).await?;
        self.triggers.credentials_ready();
        Ok(())
    }

    /// Replaces the stored password with one changed on another machine:
    /// stored only once it opens the password-check on Drive, then schedules
    /// the pending changes and starts polling as a set does. An empty
    /// password is refused.
    pub async fn replace_password(&self, password: &str) -> Result<(), PreflightError> {
        if password.is_empty() {
            return Err(PreflightError::Other("Invalid password".to_owned()));
        }
        self.preflight.replace_password_and_validate(password).await?;
        self.triggers.credentials_ready();
        Ok(())
    }
}
