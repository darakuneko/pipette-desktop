// SPDX-License-Identifier: GPL-2.0-or-later
//! The commands of the typing analytics, one module per area ([`data`],
//! [`keymaps`], [`queries`], [`range`], [`record`]), on the analytics the
//! services build (`pipette_services::analytics`). The commands wait for
//! its initialization, which starts at launch.

pub mod data;
pub mod keymaps;
pub mod queries;
pub mod range;
pub mod record;

#[cfg(test)]
pub(crate) use test_app::{manage_with_machine_id, mark_cache_fresh};

/// The analytics on a test app.
#[cfg(test)]
mod test_app {
    use std::path::Path;
    use std::sync::Arc;

    use pipette_entry_store::{RandomUuid, WriteLocks};
    use pipette_keyboard_stores::StoreContext;
    use pipette_services::analytics::{Analytics, AnalyticsDeps, build};
    use pipette_typing_analytics::MachineIdentity;
    use tauri::{AppHandle, Manager, Runtime};

    use crate::app_config::AppConfig;

    /// Manages the analytics of `user_data` with a fixed machine id, so the
    /// machine hash of a test does not depend on the machine it runs on.
    /// The deleted-ranges files are written under the write locks of the
    /// stores when the app manages them, else under locks of its own.
    pub(crate) fn manage_with_machine_id<R: Runtime>(
        app: &AppHandle<R>,
        user_data: &Path,
        machine_id: &'static str,
    ) {
        let identity =
            MachineIdentity::new(user_data, Arc::new(RandomUuid), Box::new(move || Ok(machine_id.into())));
        let locks =
            app.try_state::<StoreContext>().map_or_else(|| Arc::new(WriteLocks::new()), |s| s.shared_locks());
        let sync = app.clone();
        let Analytics { analytics, recorder, ops, sync_runtime } = build(AnalyticsDeps {
            user_data,
            identity,
            locks,
            config: app.try_state::<AppConfig>().map(|config| Arc::clone(config.inner())),
            notify: Arc::new(move |unit| crate::sync_commands::triggers::notify_change(&sync, unit)),
            runtime: tauri::async_runtime::handle().inner().clone(),
        });
        app.manage(sync_runtime);
        app.manage(recorder);
        app.manage(ops);
        app.manage(analytics);
    }

    /// Marks the cache of `user_data` up to date for the machine `machine_id`,
    /// writing the installation id that hash takes, so the initialization of a
    /// test needs no rebuild.
    pub(crate) fn mark_cache_fresh(user_data: &Path, machine_id: &'static str) {
        use pipette_typing_analytics::sync_state::{TypingSyncState, save_sync_state};
        let identity =
            MachineIdentity::new(user_data, Arc::new(RandomUuid), Box::new(move || Ok(machine_id.into())));
        let hash = identity.machine_hash().unwrap();
        save_sync_state(user_data, &TypingSyncState::empty(&hash)).unwrap();
    }
}
