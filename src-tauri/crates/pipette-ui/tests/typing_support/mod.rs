// SPDX-License-Identifier: GPL-2.0-or-later
//! Stand-ins for what the typing test screen is given.

#![allow(dead_code)] // each test file uses a part of them

pub mod screen;
mod services;

pub use services::Services;

use std::sync::{Mutex, MutexGuard, PoisonError};

use pipette_js_json::{Object, Value};
use pipette_session::TypingRecorder;
use pipette_typing_test::memory::TypingTestMemory;
use pipette_typing_test::results::TypingTestResult;
use pipette_typing_test::run_log::RunKeystrokeLog;
use pipette_ui::typing_test::{TypingSettings, TypingStore};

pub fn json(text: &str) -> Value {
    pipette_js_json::parse(text).expect("json")
}

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the screen asked to keep and record.
#[derive(Default)]
pub struct Kept {
    calls: Mutex<Vec<String>>,
    pub memory: Mutex<Option<TypingTestMemory>>,
    pub settings: Mutex<Object>,
}

impl Kept {
    pub fn push(&self, call: String) {
        lock(&self.calls).push(call);
    }

    pub fn calls(&self, of: &str) -> Vec<String> {
        lock(&self.calls).iter().filter(|call| call.starts_with(of)).cloned().collect()
    }

    /// The last value written to a setting.
    pub fn setting(&self, key: &str) -> Option<Value> {
        lock(&self.settings).get(key).cloned()
    }
}

impl TypingStore for Kept {
    fn save_result(&self, uid: &str, result: &TypingTestResult) {
        self.push(format!("result {uid} {}", result.wpm()));
    }

    fn rename_result(&self, _: &str, _: &str, name: &str) {
        self.push(format!("rename {name}"));
    }

    fn delete_result(&self, uid: &str, date: &str) {
        self.push(format!("delete {uid} {date}"));
    }

    fn save_run_log(&self, _: &str, _: &RunKeystrokeLog) {
        self.push("log".to_owned());
    }

    fn save_memory(&self, uid: &str, memory: &TypingTestMemory) {
        *lock(&self.memory) = Some(memory.clone());
        self.push(format!("memory {uid} {}", memory.text_id));
    }

    fn clear_memory(&self, uid: &str) {
        self.push(format!("clear {uid}"));
    }
}

impl TypingSettings for Kept {
    fn patch(&self, _: &str, fields: Object) {
        let mut settings = lock(&self.settings);
        for (key, value) in fields.iter() {
            settings.insert(key.clone(), value.clone());
        }
    }
}

impl TypingRecorder for Kept {
    fn event(&self, _: Value) {
        self.push("event".to_owned());
    }

    fn flush(&self, uid: &str) {
        self.push(format!("flush {uid}"));
    }

    fn keymap_snapshot(&self, _: Value) {}
}
