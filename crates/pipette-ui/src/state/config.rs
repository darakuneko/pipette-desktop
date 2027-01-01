// SPDX-License-Identifier: GPL-2.0-or-later
//! The app config (`config.json`) as an entity. The store reads its file on
//! every call, so the values are kept here and follow the store's changes.

use std::sync::Arc;

use gpui_kit::{App, AppContext as _, Context, Entity};
use pipette_app_config::{AppConfigStore, Object, Value};

pub struct ConfigModel {
    store: Arc<AppConfigStore>,
    values: Object,
}

impl ConfigModel {
    pub fn new(store: Arc<AppConfigStore>, cx: &mut App) -> Entity<Self> {
        let values = store.get_all().unwrap_or_else(|err| {
            log::error!("The app config could not be read: {err}");
            Object::new()
        });
        cx.new(|_| Self { store, values })
    }

    pub fn value(&self, key: &str) -> Option<&Value> {
        self.values.get(key)
    }

    /// The text of `key`, unless it is empty or no text.
    pub fn text(&self, key: &str) -> Option<&str> {
        self.value(key).and_then(Value::as_str).filter(|text| !text.is_empty())
    }

    pub fn flag(&self, key: &str) -> bool {
        matches!(self.value(key), Some(Value::Bool(true)))
    }

    pub fn number(&self, key: &str) -> Option<f64> {
        match self.value(key) {
            Some(Value::Number(n)) => Some(*n),
            _ => None,
        }
    }

    /// Stores a value; a failure is logged and leaves the shown value.
    pub fn set(&mut self, key: &str, value: Value, cx: &mut Context<Self>) {
        match self.store.set(key, value.clone()) {
            Ok(()) => self.changed(key, value, cx),
            Err(err) => log::error!("The app config could not be written: {err}"),
        }
    }

    /// A key was stored, by this entity or elsewhere.
    pub fn changed(&mut self, key: &str, value: Value, cx: &mut Context<Self>) {
        if self.values.get(key) != Some(&value) {
            self.values.insert(key, value);
            cx.notify();
        }
    }
}
