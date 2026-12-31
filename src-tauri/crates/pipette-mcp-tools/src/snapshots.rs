// SPDX-License-Identifier: GPL-2.0-or-later
//! The reads over the keymap snapshots the user saved and the backups the
//! writes saved, and `save_snapshot`, which needs no approval: the client
//! asked for a named save.

use std::collections::HashSet;

use pipette_keyboard_stores::{SnapshotError, list_snapshots, load_snapshot, save_snapshot};
use pipette_services::mcp::backups;
use pipette_session::Keyboard;
use serde_json::{Value, json};

use crate::args::{as_args, optional_string};
use crate::device::{has_keymap, id_at};
use crate::json::from_js;
use crate::ports::Changed;
use crate::shown::require;
use crate::{McpTools, Result};

/// Differences listed at most; the total is always given.
const MAX_DIFFERENCES: usize = 300;
const MAX_LABEL: usize = 200;

/// Where the keymap of the snapshot `text`, saved as `id`, differs from the
/// keyboard's.
pub(crate) fn differences(keyboard: &Keyboard, id: &str, text: &str) -> Result<Value> {
    let parsed: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let stored = parsed
        .get("keymap")
        .and_then(Value::as_object)
        .ok_or_else(|| format!("snapshot {id} has no keymap"))?;
    // Stored keycodes are numbers under the protocol they were saved with.
    let protocol = parsed.get("vialProtocol").and_then(Value::as_i64).and_then(|p| i32::try_from(p).ok());
    let table = keyboard.table.with_protocol(protocol);
    let (layers, rows, cols) = (keyboard.layers(), keyboard.rows(), keyboard.cols());
    let mut differences = Vec::new();
    let mut total = 0;
    for layer in 0..layers {
        for row in 0..rows {
            for col in 0..cols {
                let key = format!("{layer},{row},{col}");
                let Some(code) = stored.get(&key).and_then(Value::as_i64) else { continue };
                let (then, now) = (table.serialize(code), id_at(keyboard, layer, row, col));
                if then == now {
                    continue;
                }
                total += 1;
                if differences.len() < MAX_DIFFERENCES {
                    differences.push(json!({
                        "layer": layer, "row": row, "col": col, "snapshot": then, "current": now,
                    }));
                }
            }
        }
    }
    let stored_layers: HashSet<&str> = stored
        .iter()
        .filter(|(_, code)| code.is_number())
        .filter_map(|(key, _)| key.split(',').next())
        .collect();
    Ok(json!({
        "uid": keyboard.uid(),
        "id": id,
        "layers": { "snapshot": stored_layers.len(), "current": layers },
        "differenceCount": total,
        "truncated": total > differences.len(),
        "differences": differences,
    }))
}

impl McpTools {
    pub(crate) fn list_snapshots(&self, args: &Value) -> Result<Value> {
        let uid = self.uid(&as_args(args)?)?;
        let entries = list_snapshots(&self.services.stores, &uid).map_err(|e| e.to_string())?;
        let snapshots: Vec<Value> = entries
            .into_iter()
            .map(|entry| {
                let entry = from_js(&entry.into());
                json!({ "id": entry["id"], "label": entry["label"], "savedAt": entry["savedAt"] })
            })
            .collect();
        Ok(json!({ "uid": uid, "snapshots": snapshots }))
    }

    pub(crate) fn diff_snapshot(&self, args: &Value) -> Result<Value> {
        let id = optional_string(&as_args(args)?, "id")?.ok_or("id is required (see list_snapshots)")?;
        let shown = require(self.shown())?;
        if !has_keymap(&shown.keyboard) {
            return Err("The keyboard has no keymap loaded yet.".into());
        }
        let text = load_snapshot(&self.services.stores, &shown.uid, &id).map_err(|e| e.to_string())?;
        differences(&shown.keyboard, &id, &text)
    }

    pub(crate) async fn list_backups(&self, args: &Value) -> Result<Value> {
        let uid = self.uid(&as_args(args)?)?;
        let user_data = self.services.analytics.user_data().to_path_buf();
        let answer = backups::answer_list(user_data, uid.clone()).await;
        if !answer.success {
            return Err(answer.error.unwrap_or_else(|| "the backups could not be read".into()));
        }
        Ok(json!({
            "uid": uid,
            "note": "Backups are stored only on this computer, are not synced, and only the latest 10 are kept.",
            "backups": answer.entries.unwrap_or_default(),
        }))
    }

    pub(crate) fn save_snapshot(&self, args: &Value) -> Result<Value> {
        let shown = require(self.shown())?;
        if self.app.quitting() {
            return Err(crate::write::QUITTING.into());
        }
        let label = optional_string(&as_args(args)?, "label")?
            .filter(|label| label.encode_utf16().count() <= MAX_LABEL)
            .ok_or_else(|| format!("label must be 1 to {MAX_LABEL} characters"))?;
        let vil = shown.keyboard.data.serialize(&shown.keyboard.table);
        let version = vil.get("version").and_then(|v| match v {
            pipette_js_json::Value::Number(n) => Some(*n),
            _ => None,
        });
        let saved = save_snapshot(
            &self.services.stores,
            &shown.uid,
            &vil.to_json_pretty(),
            &shown.device_name,
            &label,
            version,
        );
        let entry = saved.map_err(|err| match err {
            SnapshotError::MaxEntries => "this keyboard already has the most snapshots Pipette keeps; ask the user to delete one in Pipette first".to_owned(),
            err => format!("the snapshot could not be saved ({err})"),
        })?;
        self.app.changed(Changed::Snapshots(shown.uid.clone()));
        let entry = from_js(&entry.into());
        Ok(json!({ "saved": true, "id": entry["id"], "label": label }))
    }
}
