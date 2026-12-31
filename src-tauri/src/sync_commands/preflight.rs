// SPDX-License-Identifier: GPL-2.0-or-later
//! The sync-format status of the update banner (`syncFormatStatus`), on the
//! preflight the services build (`pipette_services::sync::preflight`), which
//! also sends `sync:format-status-changed`.

use std::sync::Arc;

use pipette_services::sync::preflight::refresh_if_signed_in;
use pipette_sync::format::SyncFormatStatus;
use pipette_sync::preflight::Preflight;
use tauri::State;

use crate::command_error::CommandError;

/// The sync-format status for the update banner: the one known, else a
/// check of Drive's markers when signed in. Every later change is sent as
/// `sync:format-status-changed`.
#[tauri::command]
pub async fn sync_format_status(
    preflight: State<'_, Arc<Preflight>>,
) -> Result<Option<SyncFormatStatus>, CommandError> {
    match preflight.cached_sync_format_status() {
        Some(status) => Ok(Some(status)),
        None => Ok(refresh_if_signed_in(&preflight).await),
    }
}

/// Manages the preflight of a test app on an empty in-memory Drive. Needs
/// the sync's secrets and the sync runtime (the typing analytics manage it)
/// to be managed first.
#[cfg(test)]
pub fn manage_for_tests<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    use pipette_services::sync::preflight::{build, check_at_startup};
    use pipette_typing_analytics::SyncRuntime;
    use tauri::Manager;

    let runtime = tauri::async_runtime::handle().inner().clone();
    let preflight = build(
        &app.state::<super::SyncSecrets>(),
        app.state::<SyncRuntime>().inner().clone(),
        Arc::new(pipette_drive::fake::InMemoryDrive::new()),
        crate::events::sink(app),
        runtime.clone(),
    );
    check_at_startup(&preflight, &runtime);
    app.manage(preflight);
}
