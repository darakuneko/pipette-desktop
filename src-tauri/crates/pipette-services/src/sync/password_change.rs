// SPDX-License-Identifier: GPL-2.0-or-later
//! The sync password change (`pipette_sync::password::change`) on the app's
//! state. The change of this machine is recovered once at startup.

use std::sync::Arc;

use pipette_secret_store::SecretStore;
use pipette_sync::codec::EnvelopeCrypto;
use pipette_sync::password::change::{
    PasswordChange, PasswordChangeDeps, PasswordChangeTuning, random_lock_id,
};
use pipette_sync::password::lock::LockTiming;
use pipette_sync::preflight::Preflight;
use pipette_typing_analytics::DataOps;
use tokio::runtime::Handle;

/// Builds the password change on the preflight's Drive; this machine is
/// named by the analytics' machine hash.
pub fn build(preflight: Arc<Preflight>, secrets: Arc<SecretStore>, ops: Arc<DataOps>) -> Arc<PasswordChange> {
    PasswordChange::new(PasswordChangeDeps {
        preflight,
        secrets,
        codec: Arc::new(EnvelopeCrypto),
        machine_hash: Arc::new(move || ops.analytics().machine_hash().map_err(|err| err.to_string())),
        new_lock_id: Arc::new(random_lock_id),
        lock_timing: LockTiming::default(),
        tuning: PasswordChangeTuning::default(),
    })
}

/// Starts the recovery of a change the last run left.
pub fn recover_at_startup(change: &Arc<PasswordChange>, runtime: &Handle) {
    let change = Arc::clone(change);
    runtime.spawn(async move {
        let recovery = change.recover_on_startup().await;
        log::info!("[sync] password change recovery at startup: {recovery:?}");
    });
}
