// SPDX-License-Identifier: GPL-2.0-or-later
//! The sync passes of the renderer (`syncExecute`), on the executor the
//! services build (`pipette_services::sync::passes`), which also sends the
//! progress (`sync:progress`) and the units a merge rewrote
//! (`sync:unit-applied`, and the pack lists' own events).

use std::sync::Arc;

use pipette_sync::execute::{SyncExecuteResult, SyncExecutor};
use pipette_sync::preflight::PreflightError;
use pipette_sync::scope::SyncScope;
use pipette_sync_runtime::SyncDirection;
use serde_json::Value;
use tauri::State;

use super::result::SyncOperationResult;
use crate::command_error::CommandError;

/// What `syncExecute` answers for a pass that ran or was skipped.
fn answer(result: &SyncExecuteResult) -> SyncOperationResult {
    match result {
        SyncExecuteResult::Completed => SyncOperationResult::SUCCESS.with_status("completed", None),
        SyncExecuteResult::Skipped(reason) => {
            SyncOperationResult::SUCCESS.with_status("skipped", Some(reason.as_str()))
        }
        // `success` is true: the call did not fail, the units did.
        SyncExecuteResult::Partial(units) => SyncOperationResult::SUCCESS
            .with_status("partial", None)
            .with_error(format!("{} sync unit(s) failed", units.len())),
    }
}

/// Runs a sync pass of `direction` (`'download'`, anything else uploads)
/// over `scope` (`'all'` when absent). A scope the renderer may not ask for
/// is refused before anything runs.
#[tauri::command]
pub async fn sync_execute(
    executor: State<'_, Arc<SyncExecutor>>,
    direction: String,
    scope: Option<Value>,
) -> Result<SyncOperationResult, CommandError> {
    let scope = match scope.filter(|scope| !scope.is_null()) {
        None => SyncScope::All,
        Some(raw) => match SyncScope::from_json(&raw) {
            Some(scope) => scope,
            None => return Ok(SyncOperationResult::failure("Invalid sync scope".to_owned(), None)),
        },
    };
    let direction = if direction == "download" { SyncDirection::Download } else { SyncDirection::Upload };
    Ok(match executor.execute_sync(direction, &scope).await {
        Ok(result) => {
            if direction == SyncDirection::Download {
                executor.hooks().start_polling_if_auto_sync();
            }
            answer(&result)
        }
        Err(err @ PreflightError::Credential(reason)) => {
            SyncOperationResult::from(Err(err)).with_status("skipped", Some(reason.as_str()))
        }
        Err(err) => SyncOperationResult::failure(err.to_string(), None),
    })
}

/// Manages the unit sync, the passes, their triggers and the account steps on
/// a test app.
/// Needs the preflight ([`super::preflight::manage_for_tests`]), the stores,
/// the typing analytics and the pending units to be managed first.
#[cfg(test)]
pub fn manage<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    use pipette_keyboard_stores::StoreContext;
    use pipette_services::sync::account::SyncAccount;
    use pipette_services::sync::passes::{PassDeps, Passes, build, stored_auto_sync};
    use pipette_sync::execute::PassAccount;
    use pipette_sync::preflight::Preflight;
    use pipette_sync_pending::PendingStore;
    use pipette_typing_analytics::DataOps;
    use tauri::Manager;

    let account: Arc<dyn PassAccount> = Arc::clone(&app.state::<super::SyncSecrets>().auth) as _;
    let auto_sync =
        app.try_state::<crate::app_config::AppConfig>().is_some_and(|config| stored_auto_sync(&config));
    let Passes { units, triggers, executor } = build(PassDeps {
        preflight: Arc::clone(app.state::<Arc<Preflight>>().inner()),
        stores: app.state::<StoreContext>().inner().clone(),
        ops: Arc::clone(app.state::<Arc<DataOps>>().inner()),
        pending: app.state::<PendingStore>().inner().clone(),
        account,
        auto_sync,
        events: crate::events::sink(app),
        runtime: tauri::async_runtime::handle().inner().clone(),
    });
    app.manage(SyncAccount::new(
        Arc::clone(&app.state::<super::SyncSecrets>().auth),
        Arc::clone(app.state::<Arc<Preflight>>().inner()),
        app.state::<PendingStore>().inner().clone(),
        Arc::clone(&triggers),
    ));
    app.manage(triggers);
    app.manage(units);
    app.manage(executor);
}

#[cfg(test)]
mod tests {
    use pipette_sync::execute::SkipReason;
    use serde_json::json;

    use super::*;

    #[test]
    fn answers_as_the_ipc_handler_does() {
        let json = |result: SyncExecuteResult| serde_json::to_value(answer(&result)).unwrap();
        assert_eq!(json(SyncExecuteResult::Completed), json!({ "success": true, "status": "completed" }));
        assert_eq!(
            json(SyncExecuteResult::Skipped(SkipReason::Busy)),
            json!({ "success": true, "status": "skipped", "skipReason": "busy" })
        );
        assert_eq!(
            json(SyncExecuteResult::Partial(vec!["a".into(), "b".into()])),
            json!({ "success": true, "status": "partial", "error": "2 sync unit(s) failed" })
        );
    }
}
