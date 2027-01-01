// SPDX-License-Identifier: GPL-2.0-or-later
//! The failure an install leaves for the next start, in `local/` of the
//! userData directory. The Tauri app reads and writes the same file.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::UpdateErrorCode;

pub const FAILURE_FILE: &str = "update-failed.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateFailure {
    pub version: String,
    pub code: UpdateErrorCode,
    pub release_url: String,
    /// Where the previous app was kept when it could not be put back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup_path: Option<String>,
}

fn failure_path(user_data: &Path) -> PathBuf {
    user_data.join("local").join(FAILURE_FILE)
}

/// Writes `failure` for the next start; a write that fails is logged.
pub fn write_failure(user_data: &Path, failure: &UpdateFailure) {
    let path = failure_path(user_data);
    let written = serde_json::to_vec(failure).map_err(std::io::Error::other).and_then(|text| {
        std::fs::create_dir_all(user_data.join("local"))?;
        pipette_fs::write_file_atomic(&path, &text)
    });
    if let Err(err) = written {
        log::error!("[update] failed to write {}: {err}", path.display());
    }
}

/// The failure the last install left: answered once, and the file removed. A
/// file that does not parse is removed and answers nothing.
pub fn take_failure(user_data: &Path) -> Option<UpdateFailure> {
    let path = failure_path(user_data);
    let text = std::fs::read(&path).ok()?;
    if let Err(err) = std::fs::remove_file(&path) {
        log::warn!("[update] failed to remove {}: {err}", path.display());
    }
    serde_json::from_slice(&text)
        .inspect_err(|err| log::warn!("[update] ignoring {}: {err}", path.display()))
        .ok()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // A test fails on a broken setup.

    use super::*;

    #[test]
    fn a_failure_is_answered_once_in_the_form_the_tauri_app_reads() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(take_failure(dir.path()), None);
        let failure = UpdateFailure {
            version: "0.5.0-beta.3".into(),
            code: UpdateErrorCode::Permission,
            release_url: crate::release_page_url("0.5.0-beta.3"),
            backup_path: None,
        };
        write_failure(dir.path(), &failure);
        let text = std::fs::read_to_string(failure_path(dir.path())).unwrap();
        assert_eq!(
            text,
            r#"{"version":"0.5.0-beta.3","code":"permission","releaseUrl":"https://github.com/darakuneko/pipette-desktop/releases/tag/v0.5.0-beta.3"}"#
        );
        assert_eq!(take_failure(dir.path()), Some(failure));
        assert_eq!(take_failure(dir.path()), None);
    }

    #[test]
    fn a_failure_that_does_not_parse_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("local")).unwrap();
        std::fs::write(failure_path(dir.path()), b"{").unwrap();
        assert_eq!(take_failure(dir.path()), None);
        assert!(!failure_path(dir.path()).exists());
    }
}
