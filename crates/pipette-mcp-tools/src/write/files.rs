// SPDX-License-Identifier: GPL-2.0-or-later
//! The tools that write files for the user: `save_practice_text` (a text for
//! the typing test, saved without approval like `save_snapshot`) and
//! `export_keymap` (the editor's export, whose save dialog is the user's
//! confirmation).

use pipette_keyboard_stores::{CodedStoreError, TYPING_TEXT_MAX_FILE_BYTES, TypingTextErrorCode};
use pipette_typing_text::{MAX_WORDS, parse_file_import_text};
use serde_json::{Value, json};

use super::{CANCELLED, QUITTING, SWITCHED};
use crate::args::{as_args, optional_string};
use crate::json::from_js;
use crate::ports::{Cancel, Changed, Export, ExportFormat, Exported};
use crate::shown::require;
use crate::{McpTools, Result};

const MAX_NAME: usize = 200;

/// The answer when the caller stopped waiting while the dialog was open.
const EXPORT_ABANDONED: &str = "the client stopped waiting or the time ran out while the save dialog was open; whatever the user chose there was not reported";

fn too_large() -> String {
    format!("the text is larger than {} MB", TYPING_TEXT_MAX_FILE_BYTES / (1024 * 1024))
}

impl McpTools {
    pub(crate) fn save_practice_text(&self, args: &Value) -> Result<Value> {
        let args = as_args(args)?;
        let name = optional_string(&args, "name")?
            .filter(|n| !n.trim().is_empty() && n.encode_utf16().count() <= MAX_NAME)
            .ok_or_else(|| format!("name must be 1 to {MAX_NAME} characters"))?;
        let text = args
            .get("text")
            .and_then(Value::as_str)
            .filter(|t| !t.trim().is_empty())
            .ok_or("text must be a non-empty string")?;
        // Checked here too, so an oversized text is not sent to the store.
        if text.len() as u64 > TYPING_TEXT_MAX_FILE_BYTES {
            return Err(too_large());
        }
        // One word past the cap tells whether the store cuts the text.
        let units: Vec<u16> = text.encode_utf16().collect();
        let cut = parse_file_import_text(&units, MAX_WORDS + 1).words.len() > MAX_WORDS;
        if self.app.quitting() {
            return Err(QUITTING.into());
        }
        let saved =
            self.services.typing_texts.save_text(&self.services.stores, name.as_str().into(), text.into());
        let entry = saved.map_err(|err| {
            let reason = match &err {
                CodedStoreError::Refused(TypingTextErrorCode::DuplicateName, _) => {
                    "a practice text with this name already exists; choose another name".to_owned()
                }
                CodedStoreError::Refused(TypingTextErrorCode::EmptyText, _) => {
                    "the text has no words to type".to_owned()
                }
                CodedStoreError::Refused(TypingTextErrorCode::TooLarge, _) => too_large(),
                CodedStoreError::Refused(TypingTextErrorCode::InvalidName, _) => {
                    "the name is not valid".to_owned()
                }
                other => other.to_string(),
            };
            format!("the practice text could not be saved: {reason}")
        })?;
        self.app.changed(Changed::PracticeTexts);
        let entry = from_js(&entry.into());
        let mut answer = json!({
            "saved": true,
            "id": entry["id"],
            "name": entry["name"],
            "wordCount": entry["wordCount"],
        });
        if cut && let Some(answer) = answer.as_object_mut() {
            answer.insert("note".into(), format!("only the first {MAX_WORDS} words were kept").into());
        }
        Ok(answer)
    }

    pub(crate) async fn export_keymap(&self, args: &Value, cancel: Cancel) -> Result<Value> {
        let cancel = cancel.within(std::time::Duration::from_secs(4 * 60));
        let requested = require(self.shown())?;
        let format = match as_args(args)?.get("format").and_then(Value::as_str) {
            Some("vil") => ("vil", ExportFormat::Vil),
            Some("pdf") => ("pdf", ExportFormat::Pdf),
            Some("c") => ("c", ExportFormat::KeymapC),
            _ => return Err("format must be vil, pdf or c".into()),
        };
        // Queued with the writes, so the dialog never opens over an approval.
        let _turn = self.writes.lock().await;
        if self.app.quitting() {
            return Err(QUITTING.into());
        }
        if cancel.is_cancelled() {
            return Err(CANCELLED.into());
        }
        if !self.still_shown(&requested) {
            return Err(SWITCHED.into());
        }
        // Read again: a write queued before this one may have changed it.
        let keyboard = require(self.shown())?.keyboard;
        let failed = |why: String| format!("the export failed ({why})");
        let text = match format.1 {
            ExportFormat::Vil => {
                Some(keyboard.data.serialize_vial_gui(&keyboard.table).map_err(|e| failed(e.to_string()))?)
            }
            ExportFormat::KeymapC => {
                Some(keyboard.data.keymap_c(&keyboard.table).map_err(|e| failed(e.to_string()))?)
            }
            ExportFormat::Pdf => None,
        };
        // The editor's exports name the file after the device.
        let file_name = format!("{}_current", requested.device_name);
        let export = Export { format: format.1, file_name, text, keyboard };
        // The dialog cannot be closed from here: a cancel while it is open
        // only changes what is reported.
        let exported = self.app.export(export).await;
        if cancel.is_cancelled() {
            return Err(EXPORT_ABANDONED.into());
        }
        match exported {
            Exported::Saved(path) => Ok(json!({ "saved": true, "format": format.0, "path": path })),
            Exported::Cancelled => Ok(json!({ "saved": false, "format": format.0, "reason": "cancelled" })),
            Exported::Failed(why) => Err(failed(why)),
        }
    }
}
