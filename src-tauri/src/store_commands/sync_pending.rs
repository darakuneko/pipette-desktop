// SPDX-License-Identifier: GPL-2.0-or-later
//! The pending sync units (crates/pipette-sync-pending) of the app: the
//! `syncHasPendingChanges` command of the shim
//! (src/tauri-shim/api/sync-pending.ts). The services restore them at
//! startup, send the `sync:pending-status` event (`pipette_services::pending`)
//! and write them once the quit sequence has ended.
//!
//! The pending units are only recorded here; uploading them is the sync's
//! job (`pipette_services::sync::passes`).

#[cfg(test)]
use std::path::Path;
#[cfg(test)]
use std::sync::Arc;
#[cfg(test)]
use std::time::Duration;

use pipette_sync_pending::PendingStore;
use tauri::State;

#[tauri::command]
pub fn sync_has_pending_changes(store: State<'_, PendingStore>) -> bool {
    store.has_pending_changes()
}

/// Drops every task: the delayed writes never run, so nothing is written
/// after a test's userData directory is gone.
#[cfg(test)]
struct NoWrites;

#[cfg(test)]
impl pipette_sync_pending::Scheduler for NoWrites {
    fn schedule(&self, _: Duration, _: Box<dyn FnOnce() + Send>) {}
}

/// Manages a store of `user_data` whose changes are told to `app`'s pages
/// and whose delayed writes never run, for the tests.
#[cfg(test)]
pub(crate) fn manage_without_delayed_writes<R: tauri::Runtime>(app: &tauri::AppHandle<R>, user_data: &Path) {
    use tauri::Manager;

    let events = crate::events::sink(app);
    app.manage(pipette_services::pending::restore_with(user_data, Arc::new(NoWrites), events));
}

#[cfg(test)]
mod tests {
    use super::*;
    use pipette_services::events::SYNC_PENDING_STATUS;
    use std::sync::Mutex;
    use tauri::{Listener, Manager};
    use tempfile::TempDir;

    #[test]
    fn a_change_tells_every_page_that_something_is_pending() {
        let user_data = TempDir::new().unwrap();
        let app = tauri::test::mock_app();
        manage_without_delayed_writes(app.handle(), user_data.path());
        let store = app.state::<PendingStore>().inner().clone();
        let received = Arc::new(Mutex::new(Vec::<String>::new()));
        let record = Arc::clone(&received);
        app.handle().listen_any(SYNC_PENDING_STATUS, move |event| {
            record.lock().unwrap().push(event.payload().to_owned());
        });

        store.notify_change("favorites/macro");

        assert_eq!(*received.lock().unwrap(), ["true"]);
    }
}
