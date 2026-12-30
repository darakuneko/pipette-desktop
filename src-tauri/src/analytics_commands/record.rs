// SPDX-License-Identifier: GPL-2.0-or-later
//! The recording commands of the shim's `typingAnalyticsEvent` and
//! `typingAnalyticsFlush` members (src/tauri-shim/api/typing-analytics-record.ts),
//! on the recorder of crates/pipette-typing-analytics (pipeline/), and the
//! flush the quit sequence runs.
//!
//! The renderer sends the events one after another, each after the last
//! one's answer, so the recorder takes them in the order they were typed.
//! An event that is not valid is ignored and a flush for an argument that
//! is not a keyboard uid does nothing.

use std::sync::Arc;
use std::time::Duration;

use pipette_js_json::Value;
use pipette_typing_analytics::Recorder;
use tauri::State;

use crate::command_error::CommandError;
use crate::shutdown::QuitPhase;

/// The quit sequence's preSyncFinalizers phase: when anything is buffered,
/// queued or being written, closes every session and writes everything,
/// before the pending sync units are written so the days it announces go
/// with them. The flush is queued on the recorder's chain, so a deadline
/// that drops this phase does not cut it short. `then` is how long the
/// phase waits afterwards.
pub fn quit_phase(recorder: Arc<Recorder>, name: &'static str, then: Duration) -> QuitPhase {
    QuitPhase::new(name, async move {
        if recorder.has_pending_work() {
            recorder.flush_before_quit().await;
        }
        tokio::time::sleep(then).await;
    })
}

/// An argument as the handler gets it; an absent one is undefined.
fn arg(value: Option<serde_json::Value>) -> Value {
    value.and_then(|value| pipette_js_json::parse(&value.to_string()).ok()).unwrap_or(Value::Null)
}

#[tauri::command]
pub async fn typing_analytics_event(
    recorder: State<'_, Arc<Recorder>>,
    event: Option<serde_json::Value>,
) -> Result<(), CommandError> {
    Ok(recorder.ingest(&arg(event)).await?)
}

#[tauri::command]
pub async fn typing_analytics_flush(
    recorder: State<'_, Arc<Recorder>>,
    uid: Option<serde_json::Value>,
) -> Result<(), CommandError> {
    if let Some(uid) = uid.as_ref().and_then(serde_json::Value::as_str).filter(|uid| !uid.is_empty()) {
        recorder.flush_for_uid(uid).await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use pipette_sync_pending::PendingStore;
    use serde_json::json;
    use tauri::Manager;
    use tauri::async_runtime::block_on;
    use tempfile::TempDir;

    use super::*;
    use crate::analytics_commands::{manage_with_machine_id, mark_cache_fresh};

    fn app(user_data: &TempDir) -> tauri::App<tauri::test::MockRuntime> {
        let app = tauri::test::mock_app();
        crate::store_commands::sync_pending::manage_without_delayed_writes(app.handle(), user_data.path());
        mark_cache_fresh(user_data.path(), "machine");
        manage_with_machine_id(app.handle(), user_data.path(), "machine");
        app
    }

    fn event(uid: &str) -> serde_json::Value {
        json!({ "kind": "char", "key": "a", "ts": 1_776_168_000_000_i64,
            "keyboard": { "uid": uid, "vendorId": 1, "productId": 2, "productName": "K" } })
    }

    #[test]
    fn records_an_event_and_writes_it_on_flush_into_the_pending_units() {
        let user_data = TempDir::new().unwrap();
        let app = app(&user_data);
        let recorder = || app.state::<Arc<Recorder>>();
        block_on(typing_analytics_event(recorder(), Some(event("0xA1")))).unwrap();
        block_on(typing_analytics_event(recorder(), Some(json!({ "kind": "char" })))).unwrap();
        block_on(typing_analytics_event(recorder(), None)).unwrap();
        assert!(recorder().has_pending_work());

        block_on(typing_analytics_flush(recorder(), Some(json!(7)))).unwrap();
        block_on(typing_analytics_flush(recorder(), Some(json!("")))).unwrap();
        block_on(typing_analytics_flush(recorder(), None)).unwrap();
        assert!(recorder().has_pending_work());

        block_on(typing_analytics_flush(recorder(), Some(json!("0xA1")))).unwrap();
        assert!(!recorder().has_pending_work());
        assert!(app.state::<PendingStore>().has_pending_changes());
        let devices = user_data.path().join("sync/keyboards/0xA1/devices");
        let hashes: Vec<_> = std::fs::read_dir(devices).unwrap().collect();
        assert_eq!(hashes.len(), 1);
    }
}
