// SPDX-License-Identifier: GPL-2.0-or-later

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

use pipette_js_json::{Object, Value};
use pipette_session::*;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[derive(Default)]
struct Files {
    /// Uid to text and revision.
    settings: BTreeMap<String, (String, u64)>,
    /// Texts another writer puts in place just before the next writes.
    merges: Vec<String>,
    dirs: BTreeSet<String>,
    names: BTreeMap<String, String>,
    writes: Vec<String>,
    fail_writes: bool,
}

#[derive(Default)]
pub struct FakeFiles(Mutex<Files>);

impl FakeFiles {
    pub fn put(&self, uid: &str, content: &str) {
        let mut files = lock(&self.0);
        let revision = files.settings.get(uid).map_or(1, |(_, r)| r + 1);
        files.settings.insert(uid.to_owned(), (content.to_owned(), revision));
    }

    pub fn content(&self, uid: &str) -> Option<String> {
        lock(&self.0).settings.get(uid).map(|(c, _)| c.clone())
    }

    /// Lands `content` between the next read and its write.
    pub fn merge_before_write(&self, content: &str) {
        lock(&self.0).merges.push(content.to_owned());
    }

    pub fn fail_writes(&self, fail: bool) {
        lock(&self.0).fail_writes = fail;
    }

    pub fn has_dir(&self, uid: &str) -> bool {
        lock(&self.0).dirs.contains(uid)
    }

    pub fn name(&self, uid: &str) -> Option<String> {
        lock(&self.0).names.get(uid).cloned()
    }

    /// The uids written, in order.
    pub fn writes(&self) -> Vec<String> {
        lock(&self.0).writes.clone()
    }
}

impl KeyboardFiles for FakeFiles {
    fn read_settings(&self, uid: &str) -> Result<SettingsText, String> {
        let files = lock(&self.0);
        Ok(match files.settings.get(uid) {
            Some((content, revision)) => {
                SettingsText { content: Some(content.clone()), etag: revision.to_string() }
            }
            None => SettingsText { content: None, etag: "absent".into() },
        })
    }

    fn write_settings(&self, uid: &str, content: &str, etag: &str) -> Result<WriteOutcome, String> {
        let merge = {
            let mut files = lock(&self.0);
            if files.fail_writes {
                return Err("the disk is full".into());
            }
            if files.merges.is_empty() { None } else { Some(files.merges.remove(0)) }
        };
        if let Some(merge) = merge {
            self.put(uid, &merge);
        }
        let current = self.read_settings(uid)?.etag;
        if current != etag {
            return Ok(WriteOutcome::Conflict);
        }
        self.put(uid, content);
        lock(&self.0).writes.push(uid.to_owned());
        Ok(WriteOutcome::Written)
    }

    fn ensure_dir(&self, uid: &str) -> Result<(), String> {
        lock(&self.0).dirs.insert(uid.to_owned());
        Ok(())
    }

    fn name_if_missing(&self, uid: &str, product_name: &str) {
        lock(&self.0).names.entry(uid.to_owned()).or_insert_with(|| product_name.to_owned());
    }
}

#[derive(Default)]
pub struct FakeApp {
    values: Mutex<Object>,
    sets: Mutex<Vec<(String, Value)>>,
}

impl FakeApp {
    pub fn put(&self, key: &str, value: Value) {
        lock(&self.values).insert(key, value);
    }

    pub fn value(&self, key: &str) -> Option<Value> {
        lock(&self.values).get(key).cloned()
    }

    pub fn sets_of(&self, key: &str) -> Vec<Value> {
        lock(&self.sets).iter().filter(|(k, _)| k == key).map(|(_, v)| v.clone()).collect()
    }
}

impl AppSettings for FakeApp {
    fn get(&self, key: &str) -> Option<Value> {
        self.value(key)
    }

    fn set(&self, key: &str, value: Value) -> Result<(), String> {
        lock(&self.sets).push((key.to_owned(), value.clone()));
        self.put(key, value);
        Ok(())
    }
}

/// Keeps each download until the test finishes it.
#[derive(Default)]
pub struct FakeCloud {
    asked: Mutex<Vec<DownloadScope>>,
    waiting: Mutex<Vec<SyncDone>>,
}

impl FakeCloud {
    pub fn asked(&self) -> Vec<DownloadScope> {
        lock(&self.asked).clone()
    }

    /// Ends the oldest download.
    pub fn finish(&self, outcome: SyncOutcome) {
        let done = lock(&self.waiting).remove(0);
        done(outcome);
    }

    /// Drops the oldest download without an outcome.
    pub fn abandon(&self) {
        drop(lock(&self.waiting).remove(0));
    }
}

impl CloudSync for FakeCloud {
    fn download(&self, scope: DownloadScope, done: SyncDone) {
        lock(&self.asked).push(scope);
        lock(&self.waiting).push(done);
    }
}

#[derive(Default)]
pub struct FakeRecorder {
    /// Every call, in order.
    calls: Mutex<Vec<Recorded>>,
    /// Flushes panic while set.
    pub panic_on_flush: AtomicBool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Recorded {
    Event(Value),
    Flush(String),
    Snapshot(Value),
}

impl FakeRecorder {
    pub fn calls(&self) -> Vec<Recorded> {
        lock(&self.calls).clone()
    }

    pub fn clear(&self) {
        lock(&self.calls).clear();
    }

    pub fn events(&self) -> Vec<Object> {
        self.calls()
            .into_iter()
            .filter_map(|c| match c {
                Recorded::Event(Value::Object(o)) => Some(o),
                _ => None,
            })
            .collect()
    }

    pub fn flushes(&self) -> Vec<String> {
        self.calls()
            .into_iter()
            .filter_map(|c| match c {
                Recorded::Flush(uid) => Some(uid),
                _ => None,
            })
            .collect()
    }

    pub fn snapshots(&self) -> Vec<Value> {
        self.calls()
            .into_iter()
            .filter_map(|c| match c {
                Recorded::Snapshot(v) => Some(v),
                _ => None,
            })
            .collect()
    }
}

impl TypingRecorder for FakeRecorder {
    fn event(&self, event: Value) {
        lock(&self.calls).push(Recorded::Event(event));
    }

    fn flush(&self, uid: &str) {
        assert!(!self.panic_on_flush.load(Ordering::SeqCst), "a bug of the recorder");
        lock(&self.calls).push(Recorded::Flush(uid.to_owned()));
    }

    fn keymap_snapshot(&self, snapshot: Value) {
        lock(&self.calls).push(Recorded::Snapshot(snapshot));
    }
}
