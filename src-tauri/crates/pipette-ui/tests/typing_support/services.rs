// SPDX-License-Identifier: GPL-2.0-or-later
//! Word lists, texts and results held in memory.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use pipette_js_json::Value;
use pipette_ui::typing_test::{Answer, TypingServices};

fn json(text: &str) -> Value {
    pipette_js_json::parse(text).expect("json")
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Word lists and texts held in memory.
#[derive(Default)]
pub struct Services {
    pub calls: Mutex<Vec<String>>,
    /// The lists of each provider, with their `status`.
    pub lists: Mutex<HashMap<&'static str, Vec<Value>>>,
    /// The packs by name.
    pub packs: Mutex<HashMap<String, Value>>,
    /// The texts' `{meta, data}` records.
    pub records: Mutex<Vec<Value>>,
    pub results: Mutex<Vec<Value>>,
    /// What the next import answers.
    pub import: Mutex<Option<Value>>,
}

impl Services {
    pub fn new() -> Arc<Self> {
        Arc::default()
    }

    pub fn called(&self, of: &str) -> Vec<String> {
        lock(&self.calls).iter().filter(|call| call.starts_with(of)).cloned().collect()
    }

    fn note(&self, call: String) {
        lock(&self.calls).push(call);
    }
}

fn ready<T: Send + 'static>(value: T) -> Answer<T> {
    Box::pin(std::future::ready(value))
}

fn meta_of(record: &Value) -> Option<&Value> {
    record.as_object().and_then(|r| r.get("meta"))
}

fn id_of(record: &Value) -> Option<&str> {
    meta_of(record).and_then(Value::as_object).and_then(|m| m.get("id")).and_then(Value::as_str)
}

impl TypingServices for Services {
    fn packs(&self, provider: &'static str) -> Answer<Result<Vec<Value>, ()>> {
        self.note(format!("list {provider}"));
        ready(Ok(lock(&self.lists).get(provider).cloned().unwrap_or_default()))
    }

    fn pack(&self, _: &'static str, name: String) -> Answer<Result<Option<Value>, ()>> {
        self.note(format!("pack {name}"));
        ready(Ok(lock(&self.packs).get(&name).cloned()))
    }

    fn download_pack(&self, provider: &'static str, name: String) -> Answer<bool> {
        self.note(format!("download {provider} {name}"));
        ready(true)
    }

    fn delete_pack(&self, provider: &'static str, name: String) -> Answer<bool> {
        self.note(format!("delete {provider} {name}"));
        ready(true)
    }

    fn update_available(&self, _: &'static str) -> Answer<bool> {
        ready(false)
    }

    fn update_dataset(&self, _: &'static str) -> Answer<bool> {
        ready(false)
    }

    fn texts(&self) -> Answer<Result<Vec<Value>, ()>> {
        ready(Ok(lock(&self.records).iter().filter_map(meta_of).cloned().collect()))
    }

    fn text(&self, id: String) -> Answer<Result<Option<Value>, ()>> {
        self.note(format!("text {id}"));
        ready(Ok(lock(&self.records).iter().find(|r| id_of(r) == Some(&id)).cloned()))
    }

    fn delete_text(&self, id: String) -> Answer<bool> {
        self.note(format!("delete text {id}"));
        lock(&self.records).retain(|r| id_of(r) != Some(&id));
        ready(true)
    }

    fn import_text(&self) -> Answer<Value> {
        self.note("import".to_owned());
        let cancelled = || json(r#"{"success":false,"error":"cancelled"}"#);
        ready(lock(&self.import).take().unwrap_or_else(cancelled))
    }

    fn confirm_import(&self) -> Answer<Value> {
        self.note("confirm".to_owned());
        ready(json(r#"{"success":true}"#))
    }

    fn import_aozora(&self, work_id: String) -> Answer<Value> {
        self.note(format!("aozora {work_id}"));
        ready(json(r#"{"success":false,"errorCode":"DOWNLOAD_FAILED","error":"x"}"#))
    }

    fn all_results(&self) -> Answer<Vec<Value>> {
        ready(lock(&self.results).clone())
    }
}
