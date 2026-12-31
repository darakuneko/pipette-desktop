// SPDX-License-Identifier: GPL-2.0-or-later
//! Writing filters back over what is stored, so that what this version does
//! not read stays: an unknown property, or an unknown value of a known one.

use pipette_js_json::Value;

use super::AnalyzeFilters;

/// `current` laid over `stored`: a value is written only where `current`
/// differs from `restored`, which is what reading `stored` gives. Objects are
/// merged property by property, everything else is replaced whole. `None`
/// when nothing is stored and there is nothing to store.
pub(super) fn overlay(stored: Option<&Value>, restored: &Value, current: &Value) -> Option<Value> {
    if current == restored {
        return stored.cloned();
    }
    let (Some(restored), Some(current)) = (restored.as_object(), current.as_object()) else {
        return Some(current.clone());
    };
    let mut out = stored.and_then(Value::as_object).cloned().unwrap_or_default();
    for (key, value) in current.iter() {
        let Some(name) = key.as_str() else { continue };
        let written = match restored.get(name) {
            Some(before) => overlay(out.get(name), before, value),
            None => Some(value.clone()),
        };
        if let Some(written) = written {
            out.insert(key.clone(), written);
        }
    }
    Some(out.into())
}

impl AnalyzeFilters {
    /// What to store for these filters where `stored` is stored now: `stored`
    /// with the fields changed whose value differs from what
    /// [`AnalyzeFilters::restore`] reads from it. A value this version does
    /// not know therefore stays until the field is changed. Read `stored` at
    /// the time of writing. `None` when nothing is stored and every field has
    /// its default.
    pub fn write_back(&self, stored: Option<&Value>, current_month: &str) -> Option<Value> {
        let restored = Self::restore(stored, current_month);
        overlay(stored, &restored.to_value(), &self.to_value())
    }
}
