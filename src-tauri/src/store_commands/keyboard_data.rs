// SPDX-License-Identifier: GPL-2.0-or-later
//! The keyboard data commands of the shim's `listStoredKeyboards` and
//! `keyboardMetaNameIfMissing` (src/tauri-shim/api/keyboard-data.ts), on
//! the stores of crates/pipette-keyboard-stores, which the services build.
//! Their changes are recorded as pending sync units and flushed by the sync
//! (`pipette_services::sync::passes`).

use pipette_keyboard_stores::StoreContext;
use serde_json::Value;
use tauri::State;
use tauri::ipc::Response;

use crate::command_error::CommandError;
use crate::store_commands::blocking;

/// Manages the stores of `user_data` on a test app (the context every store
/// command shares, the pack stores' included, and the state of the typing
/// test texts), reporting their changes to the sync (the pending units, which
/// must be managed already, and the flush of them).
#[cfg(test)]
pub fn manage<R: tauri::Runtime>(app: &tauri::AppHandle<R>, user_data: &std::path::Path) {
    use std::sync::Arc;

    use pipette_keyboard_stores::TypingTextStore;
    use tauri::Manager;

    let handle = app.clone();
    let notify = Arc::new(move |unit: &str| crate::sync_commands::triggers::notify_change(&handle, unit));
    app.manage(pipette_services::stores::context(user_data, notify));
    app.manage(TypingTextStore::default());
}

/// `[{uid, name}, …]` as JSON text: a name read from the keyboard names is
/// sent as it is there, which `pipette_js_json` writes as `JSON.stringify`
/// does.
#[tauri::command]
pub async fn list_stored_keyboards(stores: State<'_, StoreContext>) -> Result<Response, CommandError> {
    let list = blocking(&stores, pipette_keyboard_stores::list_stored_keyboards).await?;
    Ok(Response::new(pipette_keyboard_stores::stored_keyboards_json(&list)))
}

/// Takes the arguments as any JSON value: like the handler, it does
/// nothing for a uid or name that is not a string.
#[tauri::command]
pub async fn keyboard_meta_name_if_missing(
    stores: State<'_, StoreContext>,
    uid: Option<Value>,
    name: Option<Value>,
) -> Result<(), CommandError> {
    let text = |value: Option<Value>| match value {
        Some(Value::String(text)) => Some(text),
        _ => None,
    };
    let (uid, name) = (text(uid), text(name));
    blocking(&stores, move |stores| {
        pipette_keyboard_stores::keyboard_meta_name_if_missing(stores, uid.as_deref(), name.as_deref())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use pipette_keyboard_stores::KEYBOARD_META_SYNC_UNIT;
    use pipette_sync_pending::PendingStore;
    use tauri::Manager;
    use tempfile::TempDir;

    #[test]
    fn a_change_of_the_keyboard_names_is_a_pending_sync_unit() {
        let user_data = TempDir::new().unwrap();
        let app = tauri::test::mock_app();
        crate::store_commands::sync_pending::manage_without_delayed_writes(app.handle(), user_data.path());
        manage(app.handle(), user_data.path());
        let stores = app.state::<StoreContext>();

        pipette_keyboard_stores::keyboard_meta_name_if_missing(&stores, Some("0xA1"), Some("Board")).unwrap();

        let pending = app.state::<PendingStore>();
        assert!(pending.has_pending_changes());
        assert_ne!(pending.pending_generation_of(KEYBOARD_META_SYNC_UNIT), 0);
        assert!(user_data.path().join("sync/meta/keyboard-names.json").is_file());
    }
}
