// SPDX-License-Identifier: GPL-2.0-or-later
//! The resets (`pipette_sync::reset`) with the rest of the app as they need
//! it: the sign-out that keeps the pending units, polling, the app config,
//! the key store, the log files and the typing analytics.

use std::sync::Arc;

use pipette_app_config::AppConfigStore;
use pipette_keyboard_stores::StoreContext;
use pipette_sync::account::AccountSwitcher;
use pipette_sync::preflight::{BoxFuture, Preflight};
use pipette_sync::reset::{ResetDeps, ResetHooks, Resets};
use pipette_sync::triggers::SyncTriggers;
use pipette_sync_pending::PendingStore;
use pipette_typing_analytics::{DataOps, DeleteScope};

use super::SyncSecrets;

/// What [`build`] takes.
pub struct ResetServices {
    pub preflight: Arc<Preflight>,
    pub pending: PendingStore,
    pub stores: StoreContext,
    pub ops: Arc<DataOps>,
    pub sync: SyncSecrets,
    pub triggers: Arc<SyncTriggers>,
    pub config: Arc<AppConfigStore>,
}

/// Builds the resets.
pub fn build(services: ResetServices) -> Arc<Resets> {
    let ResetServices { preflight, pending, stores, ops, sync, triggers, config } = services;
    let hooks =
        Hooks { preflight: Arc::clone(&preflight), pending: pending.clone(), ops, sync, triggers, config };
    Resets::new(ResetDeps { preflight, pending, ctx: stores, hooks: Arc::new(hooks) })
}

/// The app as the resets see it.
struct Hooks {
    preflight: Arc<Preflight>,
    pending: PendingStore,
    ops: Arc<DataOps>,
    sync: SyncSecrets,
    triggers: Arc<SyncTriggers>,
    config: Arc<AppConfigStore>,
}

impl ResetHooks for Hooks {
    fn sign_out_keeping_pending_locked(&self) -> BoxFuture<'_, Result<(), String>> {
        let switcher = AccountSwitcher::new(
            self.preflight.runtime().clone(),
            self.pending.clone(),
            Arc::clone(&self.sync.auth),
        );
        Box::pin(
            async move { switcher.sign_out_keeping_pending_locked().await.map_err(|err| err.to_string()) },
        )
    }

    fn stop_polling(&self) {
        self.triggers.poller().stop_polling();
    }

    fn clear_app_config(&self) -> Result<(), String> {
        // The config's listeners apply the cleared values: the sync's
        // autoSync and whatever the shell does for its own settings.
        self.config.clear_and_notify().map_err(|err| err.to_string())
    }

    fn forget_secret_key(&self) -> BoxFuture<'_, ()> {
        let secrets = Arc::clone(&self.sync.secrets);
        Box::pin(async move {
            if let Err(err) = secrets.delete_key().await {
                log::warn!("[sync] the key store entry of the removed secrets stays: {err}");
            }
        })
    }

    fn clear_logs(&self) {
        // The cleared config has Debug Mode off (unset), and the clear tells
        // the listeners only the keys with a default, which debugMode lacks:
        // the files stop and are removed here, under one lock.
        if let Err(err) = pipette_logger::set_file_enabled(false) {
            log::warn!("[sync] some log files were not removed: {err}");
        }
    }

    fn typing_keyboards(&self) -> BoxFuture<'_, Result<Vec<String>, String>> {
        let analytics = Arc::clone(self.ops.analytics());
        Box::pin(async move {
            let ready = analytics.ready().await.map_err(|err| err.to_string())?;
            let keyboards = ready
                .db
                .call(|db| db.keyboards_with_typing_data())
                .await
                .map_err(|err| err.to_string())?
                .map_err(|err| err.to_string())?;
            Ok(keyboards.into_iter().map(|keyboard| keyboard.uid).collect())
        })
    }

    fn delete_all_typing_for_keyboard<'a>(&'a self, uid: &'a str) -> BoxFuture<'a, Result<(), String>> {
        let ops = Arc::clone(&self.ops);
        Box::pin(async move {
            let cutoff = ops.analytics().now_ms();
            ops.delete_all_for_keyboard(uid, cutoff, DeleteScope::All)
                .await
                .map(|_| ())
                .map_err(|err| err.to_string())
        })
    }
}
