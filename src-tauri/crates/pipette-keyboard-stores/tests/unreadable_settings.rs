// SPDX-License-Identifier: GPL-2.0-or-later
//! A settings file that cannot be read is neither absent nor written over,
//! and one that holds no JSON object is set aside before a write replaces it.

#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::fs;

use common::Harness;
use pipette_keyboard_stores::{
    SETTINGS_ETAG_ABSENT, SettingsWrite, read_pipette_settings, write_pipette_settings,
};

const UID: &str = "0xA1B2";
const DIR: &str = "sync/keyboards/0xA1B2";
const FILE: &str = "sync/keyboards/0xA1B2/pipette_settings.json";
const NEW: &str = r#"{"_rev":1,"keyboardLayout":"qwerty","autoAdvance":true}"#;

/// The set-aside copies of the settings file.
fn copies(h: &Harness) -> Vec<String> {
    fs::read_dir(h.user_data().join(DIR))
        .unwrap()
        .flatten()
        .filter(|item| item.file_name().to_string_lossy().starts_with("pipette_settings.json.corrupt-"))
        .map(|item| fs::read_to_string(item.path()).unwrap())
        .collect()
}

#[test]
fn a_write_over_a_file_that_holds_no_object_sets_it_aside() {
    for content in [r#"{"keyboardLayout":"#, "", "[1]", "null", "\"x\"", "\u{feff}{}"] {
        let h = Harness::new();
        h.write(FILE, content);
        let read = read_pipette_settings(&h.ctx, UID).unwrap();
        assert_eq!(read.content.as_deref(), Some(content));
        assert!(copies(&h).is_empty(), "{content:?}: a read changes nothing");

        let written = write_pipette_settings(&h.ctx, UID, NEW, &read.etag).unwrap();

        assert_eq!(written, SettingsWrite::Written, "{content:?}");
        assert_eq!(copies(&h), [content], "{content:?}");
        assert_eq!(fs::read_to_string(h.user_data().join(FILE)).unwrap(), NEW);
    }
}

#[test]
fn a_write_over_an_object_keeps_no_copy() {
    let h = Harness::new();
    h.write(FILE, r#"{"keyboardLayout":5,"newer":true}"#);
    let read = read_pipette_settings(&h.ctx, UID).unwrap();
    write_pipette_settings(&h.ctx, UID, NEW, &read.etag).unwrap();
    assert!(copies(&h).is_empty());
}

#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_read_is_not_absent_and_is_not_written_over() {
    use std::fs::Permissions;
    use std::os::unix::fs::PermissionsExt;

    let h = Harness::new();
    h.write(FILE, r#"{"keyboardLayout":"dvorak"}"#);
    let path = h.user_data().join(FILE);
    fs::set_permissions(&path, Permissions::from_mode(0o000)).unwrap();
    // Root reads it anyway.
    if fs::read(&path).is_ok() {
        return;
    }
    let read = read_pipette_settings(&h.ctx, UID);
    let written = write_pipette_settings(&h.ctx, UID, NEW, SETTINGS_ETAG_ABSENT);
    fs::set_permissions(&path, Permissions::from_mode(0o644)).unwrap();

    assert!(read.is_err(), "{read:?}");
    assert!(written.is_err(), "{written:?}");
    assert_eq!(fs::read_to_string(&path).unwrap(), r#"{"keyboardLayout":"dvorak"}"#);
    assert!(h.notified().is_empty());
}

/// A copy goes after its 30 days, at the next write.
#[test]
fn a_write_removes_the_copies_that_have_expired() {
    let h = Harness::new();
    // Set aside in 1970, and under a time still to come.
    let old = h.user_data().join(DIR).join("pipette_settings.json.corrupt-1000");
    let recent = h.user_data().join(DIR).join("pipette_settings.json.corrupt-99999999999999");
    h.write(&format!("{DIR}/pipette_settings.json.corrupt-1000"), "old");
    h.write(&format!("{DIR}/pipette_settings.json.corrupt-99999999999999"), "recent");

    write_pipette_settings(&h.ctx, UID, NEW, SETTINGS_ETAG_ABSENT).unwrap();

    assert!(!old.exists());
    assert!(recent.exists());
}

/// A file nested too deeply to check here is a settings object to the app
/// that reads it, so it is written over as one.
#[test]
fn a_write_over_a_file_nested_too_deeply_is_not_refused() {
    let h = Harness::new();
    let deep = format!(r#"{{"_rev":1,"newer":{}{}}}"#, "[".repeat(1001), "]".repeat(1001));
    h.write(FILE, &deep);
    let read = read_pipette_settings(&h.ctx, UID).unwrap();

    let written = write_pipette_settings(&h.ctx, UID, NEW, &read.etag).unwrap();

    assert_eq!(written, SettingsWrite::Written);
    assert!(copies(&h).is_empty());
}
