// SPDX-License-Identifier: GPL-2.0-or-later
//! The backups an MCP write saves before it changes a keyboard, under
//! `<userData>/mcp/backups/{uid}/{id}.json`. They stay on this machine (not
//! synced) and only the newest [`MAX_BACKUPS`] of a keyboard are kept. Turning
//! the MCP integration off keeps them; Reset Local Data (keyboard data) and
//! Reset Keyboard Data remove them (crates/pipette-sync/src/reset/local.rs).
//!
//! A file holds `{ id, label, savedAt, json }`: `json` is the page's
//! serialized keyboard as text. An id is the save time in milliseconds,
//! raised past the newest existing id, so ids sort by age.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use pipette_entry_store::is_safe_key;
use serde::{Deserialize, Serialize};

use crate::command_error::CommandError;

pub const MAX_BACKUPS: usize = 10;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupMeta {
    pub id: String,
    pub label: String,
    pub saved_at: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupFile {
    #[serde(flatten)]
    meta: BackupMeta,
    json: String,
}

/// What a backup command answers.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupAnswer {
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entry: Option<BackupMeta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entries: Option<Vec<BackupMeta>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl BackupAnswer {
    fn failed(error: impl ToString) -> Self {
        Self { success: false, entry: None, entries: None, data: None, error: Some(error.to_string()) }
    }
}

pub fn backups_dir(user_data: &Path) -> PathBuf {
    pipette_mcp_wire::mcp_dir(user_data).join("backups")
}

fn keyboard_dir(user_data: &Path, uid: &str) -> io::Result<PathBuf> {
    if is_safe_key(uid) {
        Ok(backups_dir(user_data).join(uid))
    } else {
        Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid uid"))
    }
}

fn is_backup_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 20 && id.bytes().all(|b| b.is_ascii_digit())
}

/// The ids in `dir`, oldest first.
fn ids(dir: &Path) -> io::Result<Vec<u64>> {
    let read = match fs::read_dir(dir) {
        Ok(read) => read,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    let mut ids: Vec<u64> = read
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name();
            let id = name.to_str()?.strip_suffix(".json")?;
            if is_backup_id(id) { id.parse().ok() } else { None }
        })
        .collect();
    ids.sort_unstable();
    Ok(ids)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// Saves a backup and removes the oldest past [`MAX_BACKUPS`].
pub fn save(user_data: &Path, uid: &str, json: &str, label: &str, now: u64) -> io::Result<BackupMeta> {
    let dir = keyboard_dir(user_data, uid)?;
    fs::create_dir_all(&dir)?;
    let existing = ids(&dir)?;
    let id = existing.last().map_or(now, |&newest| now.max(newest + 1));
    let meta = BackupMeta { id: id.to_string(), label: label.to_owned(), saved_at: now };
    let file = BackupFile { meta: meta.clone(), json: json.to_owned() };
    let text = serde_json::to_string(&file).map_err(io::Error::other)?;
    pipette_fs::write_file_atomic(&dir.join(format!("{id}.json")), text.as_bytes())?;
    let count = existing.len() + 1;
    for old in existing.iter().take(count.saturating_sub(MAX_BACKUPS)) {
        if let Err(err) = fs::remove_file(dir.join(format!("{old}.json"))) {
            log::warn!("[mcp] failed to remove an old backup: {err}");
        }
    }
    Ok(meta)
}

/// The backups of `uid`, newest first. A file that cannot be read is left out.
pub fn list(user_data: &Path, uid: &str) -> io::Result<Vec<BackupMeta>> {
    let dir = keyboard_dir(user_data, uid)?;
    Ok(ids(&dir)?
        .into_iter()
        .rev()
        .filter_map(|id| read(&dir, &id.to_string()).ok().map(|file| file.meta))
        .collect())
}

fn read(dir: &Path, id: &str) -> io::Result<BackupFile> {
    if !is_backup_id(id) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid backup id"));
    }
    let text = fs::read_to_string(dir.join(format!("{id}.json")))?;
    serde_json::from_str(&text).map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))
}

/// The serialized keyboard backup `id` of `uid` holds.
pub fn load(user_data: &Path, uid: &str, id: &str) -> io::Result<String> {
    let dir = keyboard_dir(user_data, uid)?;
    read(&dir, id).map(|file| file.json)
}

fn answer(
    user_data: PathBuf,
    run: impl FnOnce(&Path) -> io::Result<BackupAnswer> + Send + 'static,
) -> BackupAnswer {
    run(&user_data).unwrap_or_else(|err| {
        if err.kind() == io::ErrorKind::NotFound {
            BackupAnswer::failed("backup not found")
        } else {
            BackupAnswer::failed(err)
        }
    })
}

async fn blocking(
    user_data: PathBuf,
    run: impl FnOnce(&Path) -> io::Result<BackupAnswer> + Send + 'static,
) -> BackupAnswer {
    tauri::async_runtime::spawn_blocking(move || answer(user_data, run))
        .await
        .unwrap_or_else(BackupAnswer::failed)
}

#[tauri::command]
pub async fn mcp_backup_save(
    user_data: tauri::State<'_, crate::UserDataDir>,
    uid: String,
    json: String,
    label: String,
) -> Result<BackupAnswer, CommandError> {
    Ok(blocking(user_data.0.clone(), move |dir| {
        let entry = save(dir, &uid, &json, &label, now_ms())?;
        Ok(BackupAnswer { success: true, entry: Some(entry), entries: None, data: None, error: None })
    })
    .await)
}

#[tauri::command]
pub async fn mcp_backup_list(
    user_data: tauri::State<'_, crate::UserDataDir>,
    uid: String,
) -> Result<BackupAnswer, CommandError> {
    Ok(blocking(user_data.0.clone(), move |dir| {
        let entries = list(dir, &uid)?;
        Ok(BackupAnswer { success: true, entry: None, entries: Some(entries), data: None, error: None })
    })
    .await)
}

#[tauri::command]
pub async fn mcp_backup_load(
    user_data: tauri::State<'_, crate::UserDataDir>,
    uid: String,
    id: String,
) -> Result<BackupAnswer, CommandError> {
    Ok(blocking(user_data.0.clone(), move |dir| {
        let data = load(dir, &uid, &id)?;
        Ok(BackupAnswer { success: true, entry: None, entries: None, data: Some(data), error: None })
    })
    .await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_newest_ten_and_lists_them_newest_first() {
        let dir = tempfile::tempdir().expect("tempdir");
        for i in 0..12u64 {
            save(dir.path(), "abc", &format!("{{\"n\":{i}}}"), &format!("b{i}"), 1000).expect("save");
        }
        let listed = list(dir.path(), "abc").expect("list");
        assert_eq!(listed.len(), MAX_BACKUPS);
        assert_eq!(listed[0].label, "b11");
        assert_eq!(listed[9].label, "b2");
        // Saves in the same millisecond still get rising ids.
        assert_eq!(listed[0].id, "1011");
        assert_eq!(load(dir.path(), "abc", &listed[0].id).expect("load"), "{\"n\":11}");
    }

    #[test]
    fn refuses_a_uid_or_id_that_leaves_the_directory() {
        let dir = tempfile::tempdir().expect("tempdir");
        for uid in ["..", "../x", "a/b", "", "a\\b", "a.b"] {
            assert!(save(dir.path(), uid, "{}", "x", 1).is_err(), "{uid}");
            assert!(list(dir.path(), uid).is_err(), "{uid}");
        }
        save(dir.path(), "abc", "{}", "x", 5).expect("save");
        for id in ["../5", "5.json", "", "x"] {
            assert!(load(dir.path(), "abc", id).is_err(), "{id}");
        }
    }

    #[test]
    fn a_keyboard_without_backups_lists_none() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(list(dir.path(), "abc").expect("list").is_empty());
        assert_eq!(load(dir.path(), "abc", "1").expect_err("missing").kind(), io::ErrorKind::NotFound);
    }
}
