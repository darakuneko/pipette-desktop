// SPDX-License-Identifier: GPL-2.0-or-later
//! The app's side of the automatic sync triggers (`pipette_sync::triggers`,
//! built and started by the services): the app config's `autoSync` turns
//! them on and off ([`on_auto_sync_changed`]), and the sign-in, the
//! sign-out, a stored password, the passes and the quit sequence call them
//! directly. The sync-format status of an account that signs in is checked
//! by the sign-in's account listener (`pipette_services::sync::preflight`).

use std::sync::Arc;

pub use pipette_sync::triggers::SyncTriggers;
use tauri::{AppHandle, Manager, Runtime};

/// The triggers of `app`, once managed.
pub fn triggers<R: Runtime>(app: &AppHandle<R>) -> Option<Arc<SyncTriggers>> {
    app.try_state::<Arc<SyncTriggers>>().map(|state| Arc::clone(state.inner()))
}

/// Records a change of `unit` for a test app's stores and recorder, and
/// pushes the flush out. Before the triggers exist the change is only
/// recorded.
#[cfg(test)]
pub fn notify_change<R: Runtime>(app: &AppHandle<R>, unit: &str) {
    if let Some(triggers) = triggers(app) {
        triggers.notify_change(unit);
    } else if let Some(pending) = app.try_state::<pipette_sync_pending::PendingStore>() {
        pending.notify_change(unit);
    }
}

/// The app config's `autoSync` changed.
pub fn on_auto_sync_changed<R: Runtime>(app: &AppHandle<R>, on: bool) {
    if let Some(triggers) = triggers(app) {
        triggers.set_auto_sync(on);
    }
}
