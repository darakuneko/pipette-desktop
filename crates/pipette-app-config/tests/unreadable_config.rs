// SPDX-License-Identifier: GPL-2.0-or-later
//! A config file that cannot be used: the app still starts, and no set
//! writes over what it could not read.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::fs;

use pipette_app_config::{AppConfigStore, CONFIG_FILE_NAME};

#[test]
fn a_set_over_a_file_damaged_while_running_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let store = AppConfigStore::open(dir.path());
    let path = dir.path().join(CONFIG_FILE_NAME);
    fs::write(&path, r#"{"theme":"dark","#).unwrap();
    assert!(store.set("zoomFactor", 150.0.into()).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), r#"{"theme":"dark","#);
}

#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_read_is_not_written_over_at_start_or_by_a_set() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(CONFIG_FILE_NAME);
    fs::write(&path, r#"{"theme":"dark"}"#).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&path).is_ok() {
        return;
    }
    let store = AppConfigStore::open(dir.path());
    let set = store.set("zoomFactor", 150.0.into());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(set.is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), r#"{"theme":"dark"}"#);
}
