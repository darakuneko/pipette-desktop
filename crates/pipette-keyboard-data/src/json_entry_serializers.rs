// SPDX-License-Identifier: GPL-2.0-or-later
//! The JSON text of the entry editors
//! (`src/renderer/components/editors/json-entry-serializers.ts`).

use pipette_js_json::{Object, Value};
use pipette_keycodes::{KeycodeTable, is_keycode_number};

use crate::js;
use crate::macros::{MacroAction, macro_actions_to_value, parse_macro_input};

/// Why the text of an entry editor was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryJsonError {
    /// Not JSON, or not the expected number of entries.
    InvalidJson,
    InvalidEntry {
        index: usize,
    },
    UnknownKeycode {
        keycode: String,
    },
}

/// Whether the editor text `keycode` is a keycode: a known name, or an
/// expression with a keycode value.
pub fn is_valid_keycode(keycode: &str, table: &KeycodeTable) -> bool {
    let code = table.deserialize(keycode);
    is_keycode_number(code) && (table.serialize(code) == keycode || code != 0 || keycode == "KC_NO")
}

const COMBO_FIELDS: [&str; 5] = ["key1", "key2", "key3", "key4", "output"];

/// The name of a keycode field. A field without a whole number has no name
/// and is written as it is.
fn name_of(entry: &Value, field: &str, table: &KeycodeTable) -> Option<Value> {
    match js::property(Some(entry), field) {
        Some(Value::Number(n)) if js::is_integer(*n) => Some(js::text(&table.serialize(*n as i64))),
        other => other.cloned(),
    }
}

pub fn combo_to_json(entries: &[Value], table: &KeycodeTable) -> String {
    let tuples = entries.iter().map(|entry| {
        let fields = COMBO_FIELDS.iter().map(|f| name_of(entry, f, table).unwrap_or(Value::Null));
        Value::Array(fields.collect())
    });
    js::pretty(&Value::Array(tuples.collect()))
}

/// The text of a list of objects with these fields, the first
/// `keycode_fields` of them by name.
fn records_to_json(
    entries: &[Value],
    fields: &[&str],
    keycode_fields: usize,
    table: &KeycodeTable,
) -> String {
    let records = entries.iter().map(|entry| {
        let mut record = Object::new();
        for (i, field) in fields.iter().enumerate() {
            let value = if i < keycode_fields {
                name_of(entry, field, table)
            } else {
                js::property(Some(entry), field).cloned()
            };
            if let Some(value) = value {
                record.insert(*field, value);
            }
        }
        Value::Object(record)
    });
    js::pretty(&Value::Array(records.collect()))
}

const KEY_OVERRIDE_FIELDS: [&str; 8] = [
    "triggerKey",
    "replacementKey",
    "layers",
    "triggerMods",
    "negativeMods",
    "suppressedMods",
    "options",
    "enabled",
];
const ALT_REPEAT_FIELDS: [&str; 5] = ["lastKey", "altKey", "allowedMods", "options", "enabled"];

pub fn key_override_to_json(entries: &[Value], table: &KeycodeTable) -> String {
    records_to_json(entries, &KEY_OVERRIDE_FIELDS, 2, table)
}

pub fn alt_repeat_key_to_json(entries: &[Value], table: &KeycodeTable) -> String {
    records_to_json(entries, &ALT_REPEAT_FIELDS, 2, table)
}

/// The list in `json`, which must have `expected` items.
fn parse_list(json: &str, expected: usize) -> Result<Vec<Value>, EntryJsonError> {
    match pipette_js_json::parse(json) {
        Ok(Value::Array(items)) if items.len() == expected => Ok(items),
        _ => Err(EntryJsonError::InvalidJson),
    }
}

/// The number of the keycode name `value`.
fn keycode(value: Option<&Value>, index: usize, table: &KeycodeTable) -> Result<Value, EntryJsonError> {
    let Some(Value::String(name)) = value else { return Err(EntryJsonError::InvalidEntry { index }) };
    let name = name.to_string_lossy();
    if !is_valid_keycode(&name, table) {
        return Err(EntryJsonError::UnknownKeycode { keycode: name.into_owned() });
    }
    Ok(js::num(table.deserialize(&name) as f64))
}

/// The entries of a combo editor's text, as objects.
pub fn parse_combo(json: &str, expected: usize, table: &KeycodeTable) -> Result<Vec<Value>, EntryJsonError> {
    let items = parse_list(json, expected)?;
    items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let fields = js::array(Some(item))
                .filter(|f| f.len() == 5)
                .ok_or(EntryJsonError::InvalidEntry { index })?;
            let mut entry = Object::new();
            for (field, value) in COMBO_FIELDS.iter().zip(fields) {
                entry.insert(*field, keycode(Some(value), index, table)?);
            }
            Ok(Value::Object(entry))
        })
        .collect()
}

/// The entries of an editor whose items are objects: two keycodes, then
/// whole numbers up to their maximum, then `enabled`.
fn parse_records(
    json: &str,
    expected: usize,
    keycodes: [&str; 2],
    numbers: &[(&str, f64)],
    table: &KeycodeTable,
) -> Result<Vec<Value>, EntryJsonError> {
    let items = parse_list(json, expected)?;
    items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let invalid = EntryJsonError::InvalidEntry { index };
            let item = item.as_object().ok_or(invalid.clone())?;
            let mut entry = Object::new();
            for field in keycodes {
                entry.insert(field, keycode(item.get(field), index, table)?);
            }
            for &(field, max) in numbers {
                let value = js::number(item.get(field))
                    .filter(|n| js::is_integer(*n) && (0.0..=max).contains(n))
                    .ok_or(invalid.clone())?;
                entry.insert(field, js::num(value));
            }
            let enabled = js::boolean(item.get("enabled")).ok_or(invalid)?;
            entry.insert("enabled", Value::Bool(enabled));
            Ok(Value::Object(entry))
        })
        .collect()
}

pub fn parse_key_override(
    json: &str,
    expected: usize,
    table: &KeycodeTable,
) -> Result<Vec<Value>, EntryJsonError> {
    let numbers = [
        ("layers", 65535.0),
        ("triggerMods", 255.0),
        ("negativeMods", 255.0),
        ("suppressedMods", 255.0),
        ("options", 127.0),
    ];
    parse_records(json, expected, ["triggerKey", "replacementKey"], &numbers, table)
}

pub fn parse_alt_repeat_key(
    json: &str,
    expected: usize,
    table: &KeycodeTable,
) -> Result<Vec<Value>, EntryJsonError> {
    let numbers = [("allowedMods", 255.0), ("options", 7.0)];
    parse_records(json, expected, ["lastKey", "altKey"], &numbers, table)
}

pub fn macro_to_json(macros: &[Vec<MacroAction>], table: &KeycodeTable) -> String {
    let items = macros.iter().map(|actions| macro_actions_to_value(actions, table));
    js::pretty(&Value::Array(items.collect()))
}

/// The macros of a macro editor's text.
pub fn parse_macro(
    json: &str,
    expected: usize,
    vial_protocol: i32,
    table: &KeycodeTable,
) -> Result<Vec<Vec<MacroAction>>, EntryJsonError> {
    let items = parse_list(json, expected)?;
    items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let invalid = EntryJsonError::InvalidEntry { index };
            if js::array(Some(item)).is_none() {
                return Err(invalid);
            }
            parse_macro_input(&pipette_js_json::stringify(item), vial_protocol, table).ok_or(invalid)
        })
        .collect()
}
