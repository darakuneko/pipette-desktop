// SPDX-License-Identifier: GPL-2.0-or-later
//! Settings of a keyboard whose file cannot be read or written for a moment,
//! over the store in a temporary folder.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use pipette_js_json::{Object, Value, parse};
use pipette_services::stores;
use tempfile::TempDir;

use super::{AnalyzeUpdate, KeyQueue, PatchError, SettingsBook, SettingsChange};
use crate::clock::SystemClock;
use crate::ports::AppSettings;
use crate::services_adapter::StoreFiles;
use crate::ticket::ticket;

const UID: &str = "0xA1";
#[cfg(unix)]
const STORED: &str = r#"{"_rev":1,"keyboardLayout":"german","autoAdvance":false,"layerNames":["Base","Nav"],
"viewMatrix":{"0,0":{"row":3,"col":3}},"typingTestComparisonBaselines":{"words|30":{"kind":"best"}},
"typingTestResults":[{"date":"2026-01-01T00:00:00.000Z","wpm":60,"accuracy":90,"wordCount":30,
"correctChars":100,"incorrectChars":5,"durationSeconds":30}]}"#;

struct NoApp;

impl AppSettings for NoApp {
    fn get(&self, _key: &str) -> Option<Value> {
        None
    }

    fn set(&self, _key: &str, _value: Value) -> Result<(), String> {
        Ok(())
    }
}

// Where a file cannot be made unreadable, the tests that read them are left out.
#[cfg_attr(not(unix), allow(dead_code))]
struct Rig {
    dir: TempDir,
    book: SettingsBook,
    queue: KeyQueue,
    /// The keyboards the session was asked to read again.
    read_again: Arc<Mutex<Vec<String>>>,
}

impl Rig {
    fn new(content: &str) -> Self {
        let dir = TempDir::new().unwrap();
        let folder = dir.path().join("sync/keyboards").join(UID);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("pipette_settings.json"), content).unwrap();
        let read_again = Arc::new(Mutex::new(Vec::new()));
        let asked = Arc::clone(&read_again);
        let queue = KeyQueue::default();
        let book = SettingsBook::new(
            Arc::new(StoreFiles(stores::context(dir.path(), Arc::new(|_| {})))),
            Arc::new(NoApp),
            Arc::new(SystemClock::default()),
            queue.clone(),
            Arc::new(move |uid: &str| asked.lock().unwrap().push(uid.to_owned())),
        );
        Self { dir, book, queue, read_again }
    }

    fn path(&self) -> PathBuf {
        self.dir.path().join("sync/keyboards").join(UID).join("pipette_settings.json")
    }

    fn change(&self, change: SettingsChange) -> Result<(), PatchError> {
        let (reply, answer) = ticket();
        self.book.change(UID, change, || (), reply);
        answer.wait().unwrap()
    }

    fn fields(&self, text: &str) -> Result<(), PatchError> {
        let Value::Object(fields) = parse(text).unwrap() else { panic!("not an object") };
        self.change(SettingsChange::Fields(fields))
    }

    fn stored(&self) -> serde_json::Value {
        serde_json::from_str(&fs::read_to_string(self.path()).unwrap()).unwrap()
    }
}

/// Takes the read and write permissions away; false where that changes
/// nothing, as for root.
#[cfg(unix)]
fn lock_file(path: &PathBuf, locked: bool) -> bool {
    use std::os::unix::fs::PermissionsExt;

    let mode = if locked { 0o000 } else { 0o644 };
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    !locked || fs::read(path).is_err()
}

fn value(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

#[cfg(unix)]
#[test]
fn an_unreadable_file_shows_defaults_known_as_not_read() {
    let rig = Rig::new(STORED);
    if !lock_file(&rig.path(), true) {
        return;
    }
    rig.book.open(UID);
    let shown = rig.book.current().unwrap();
    assert!(shown.unread);
    assert_eq!(shown.prefs.keyboard_layout.as_str(), Some("qwerty"));
    assert!(lock_file(&rig.path(), false));
}

#[cfg(unix)]
#[test]
fn changes_that_could_not_be_written_go_on_top_of_the_stored_file_with_the_next() {
    let rig = Rig::new(STORED);
    if !lock_file(&rig.path(), true) {
        return;
    }
    rig.book.open(UID);
    // Each is made on the defaults shown, which hold none of the stored ones.
    assert!(matches!(rig.fields(r#"{"viewMatrix":{"1,1":{"row":2,"col":1}}}"#), Err(PatchError::Io(_))));
    assert!(rig.fields(r#"{"typingTestComparisonBaselines":{"time|60":{"kind":"off"}}}"#).is_err());
    let add = AnalyzeUpdate::new(|stored| {
        let mut results = match stored {
            Some(Value::Array(results)) => results.clone(),
            _ => Vec::new(),
        };
        let new = r#"{"date":"2026-02-02T00:00:00.000Z","wpm":70,"accuracy":90,"wordCount":30,
            "correctChars":100,"incorrectChars":5,"durationSeconds":30}"#;
        results.insert(0, parse(new).unwrap());
        Some(Value::Array(results))
    });
    let added = rig.change(SettingsChange::Field { key: "typingTestResults", update: add });
    assert!(matches!(added, Err(PatchError::Io(_))), "{added:?}");
    assert!(rig.change(SettingsChange::LayerName { layer: 1, name: "Sym".into(), layers: 2 }).is_err());
    assert!(lock_file(&rig.path(), false));
    assert!(rig.read_again.lock().unwrap().is_empty());

    rig.fields(r#"{"keymapScale":1.5}"#).unwrap();

    let stored = rig.stored();
    assert_eq!(stored["keyboardLayout"], "german");
    assert_eq!(stored["keymapScale"], 1.5);
    assert_eq!(stored["layerNames"], value(r#"["Base","Sym"]"#));
    assert_eq!(stored["viewMatrix"], value(r#"{"0,0":{"row":3,"col":3},"1,1":{"row":2,"col":1}}"#));
    assert_eq!(
        stored["typingTestComparisonBaselines"],
        value(r#"{"words|30":{"kind":"best"},"time|60":{"kind":"off"}}"#)
    );
    assert_eq!(stored["typingTestResults"].as_array().unwrap().len(), 2);
    assert_eq!(*rig.read_again.lock().unwrap(), [UID]);
    // Reading it again shows what is stored.
    rig.book.reload(&[]);
    let shown = rig.book.current().unwrap();
    assert!(!shown.unread);
    assert_eq!(shown.prefs.keyboard_layout.as_str(), Some("german"));
}

#[cfg(unix)]
#[test]
fn an_empty_view_matrix_keeps_the_stored_one_and_a_reset_removes_it() {
    for (change, expected) in [
        (r#"{"viewMatrix":{}}"#, value(r#"{"0,0":{"row":3,"col":3}}"#)),
        (r#"{"viewMatrix":null}"#, serde_json::Value::Null),
    ] {
        let rig = Rig::new(STORED);
        if !lock_file(&rig.path(), true) {
            return;
        }
        rig.book.open(UID);
        assert!(rig.fields(change).is_err());
        assert!(lock_file(&rig.path(), false));
        rig.fields(r#"{"keymapScale":1.5}"#).unwrap();

        assert_eq!(rig.stored()["viewMatrix"], expected, "{change}");
    }
}

#[cfg(unix)]
#[test]
fn waiting_changes_are_saved_when_the_keyboard_is_read_again_or_closed() {
    for closed in [false, true] {
        let rig = Rig::new(STORED);
        if !lock_file(&rig.path(), true) {
            return;
        }
        rig.book.open(UID);
        assert!(rig.fields(r#"{"keymapScale":1.5}"#).is_err());
        // One more try that fails keeps them.
        rig.book.flush_waiting();
        rig.queue.wait_idle();
        assert!(lock_file(&rig.path(), false));

        if closed {
            rig.book.flush_waiting();
            rig.book.clear();
        } else {
            rig.book.open(UID);
            assert_eq!(rig.book.current().unwrap().prefs.keymap_scale, 1.5);
        }
        rig.queue.wait_idle();

        assert_eq!(rig.stored()["keymapScale"], 1.5, "{closed}");
        assert_eq!(rig.stored()["keyboardLayout"], "german", "{closed}");
    }
}

#[test]
fn a_file_written_in_place_of_a_damaged_one_keeps_naming_what_changes() {
    let rig = Rig::new("{\"_rev\":1,");
    rig.book.open(UID);
    let mut analyze = Object::new();
    analyze.insert("showBenchmark", Value::Bool(false));
    let update = AnalyzeUpdate::new(move |_| Some(Value::Object(analyze.clone())));

    rig.fields(r#"{"keymapScale":1.5}"#).unwrap();
    rig.change(SettingsChange::Analyze(update)).unwrap();
    rig.fields(r#"{"keymapScale":1.2}"#).unwrap();

    let stored = rig.stored();
    assert_eq!(stored["_afterDamage"]["fields"], value(r#"["keymapScale","analyze.showBenchmark"]"#));
    assert!(stored["_afterDamage"]["at"].is_string(), "{stored}");
    assert!(stored.get("_updatedAt").is_none(), "{stored}");
}
