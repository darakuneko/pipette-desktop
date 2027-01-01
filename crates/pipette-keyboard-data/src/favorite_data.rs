// SPDX-License-Identifier: GPL-2.0-or-later
//! The rules of favorite entries and export files.

use pipette_js_json::{Object, Value};
use pipette_keycodes::is_keycode_value;

use crate::favorite_types::{FavoriteType, keycode_fields, type_of_export_key};
use crate::js;

/// The Vial protocol of an export made without a keyboard. Only protocol 6
/// reads names with the protocol 6 numbers.
pub const FALLBACK_VIAL_PROTOCOL: u32 = 6;

/// Names that a lookup in a JavaScript object finds without the object having
/// them: the export key map counts them as its keys.
const INHERITED_KEYS: [&str; 12] = [
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
    "__proto__",
    "constructor",
    "hasOwnProperty",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toLocaleString",
    "toString",
    "valueOf",
];

/// Whether `category` is a key of the export key map, inherited ones
/// included.
pub(crate) fn is_export_category(category: &str) -> bool {
    type_of_export_key(category).is_some() || INHERITED_KEYS.contains(&category)
}

/// Whether `value` can be the Vial protocol of a local export or import.
pub fn is_valid_vial_protocol(value: &Value) -> bool {
    js::number(Some(value)).is_some_and(f64::is_finite)
}

/// The stricter rule of a Hub upload.
pub fn is_valid_hub_vial_protocol(value: &Value) -> bool {
    js::number(Some(value)).is_some_and(|n| js::is_integer(n) && n >= 0.0)
}

/// An export file of `categories` made at `exported_at`.
pub fn build_fav_export_file(vial_protocol: f64, categories: Object, exported_at: &str) -> Value {
    Value::Object(js::object([
        ("app", Some(js::text("pipette"))),
        ("version", Some(js::num(3.0))),
        ("scope", Some(js::text("fav"))),
        ("exportedAt", Some(js::text(exported_at))),
        ("vial_protocol", Some(js::num(vial_protocol))),
        ("categories", Some(Value::Object(categories))),
    ]))
}

/// Whether every keycode field of a `ty` entry holds a keycode value.
pub fn has_valid_fav_keycodes(ty: FavoriteType, data: &Value) -> bool {
    let fields = keycode_fields(ty);
    fields.is_empty()
        || data.as_object().is_some_and(|data| {
            fields.iter().all(|field| js::number(data.get(field)).is_some_and(is_keycode_value))
        })
}

/// Whether `data` has the shape of a `ty` entry.
pub fn is_valid_fav_data(ty: FavoriteType, data: &Value) -> bool {
    if ty == FavoriteType::Macro {
        return js::array(Some(data)).is_some_and(|items| {
            items
                .iter()
                .all(|item| js::array(Some(item)).is_some_and(|parts| js::string(parts.first()).is_some()))
        });
    }
    let Some(data) = data.as_object() else { return false };
    let numbers = |keys: &[&str]| keys.iter().all(|key| js::number(data.get(key)).is_some());
    let enabled = || js::boolean(data.get("enabled")).is_some();
    match ty {
        FavoriteType::TapDance => numbers(&["onTap", "onHold", "onDoubleTap", "onTapHold", "tappingTerm"]),
        FavoriteType::Combo => numbers(&["key1", "key2", "key3", "key4", "output"]),
        FavoriteType::KeyOverride => {
            numbers(&[
                "triggerKey",
                "replacementKey",
                "layers",
                "triggerMods",
                "negativeMods",
                "suppressedMods",
                "options",
            ]) && enabled()
        }
        FavoriteType::AltRepeatKey => numbers(&["lastKey", "altKey", "allowedMods", "options"]) && enabled(),
        FavoriteType::Macro => false,
    }
}

/// Whether `value` is the body of a stored `ty` favorite.
pub fn is_favorite_data_file(value: &Value, ty: FavoriteType) -> bool {
    let Some(file) = value.as_object() else { return false };
    js::string(file.get("type")).is_some_and(|t| *t == *ty.name())
        && file.get("data").is_some_and(|data| is_valid_fav_data(ty, data))
}

/// Whether `value` is a favorite export file, version 2 or 3.
pub fn is_valid_fav_export_file(value: &Value) -> bool {
    let Some(file) = value.as_object() else { return false };
    let is = |key: &str, expected: &str| js::string(file.get(key)).is_some_and(|s| *s == *expected);
    if !is("app", "pipette") || !is("scope", "fav") {
        return false;
    }
    if !matches!(js::number(file.get("version")), Some(2.0 | 3.0)) {
        return false;
    }
    if js::string(file.get("exportedAt")).is_none() {
        return false;
    }
    let protocol = file.get("vial_protocol");
    if protocol.is_some() && js::number(protocol).is_none() {
        return false;
    }
    let Some(categories) = js::record(file.get("categories")) else { return false };
    categories.iter().all(|(key, entries)| {
        is_export_category(&key.to_string_lossy())
            && js::array(Some(entries)).is_some_and(|entries| {
                entries.iter().all(|entry| {
                    entry.as_object().is_some_and(|e| {
                        js::string(e.get("label")).is_some()
                            && js::string(e.get("savedAt")).is_some()
                            && e.get("data").is_some()
                    })
                })
            })
    })
}

/// `data` with `convert` applied to each keycode field it returns a value
/// for.
fn map_keycode_fields(ty: FavoriteType, data: &Value, convert: impl Fn(&Value) -> Option<Value>) -> Value {
    let fields = keycode_fields(ty);
    let Some(object) = data.as_object().filter(|_| !fields.is_empty()) else { return data.clone() };
    let mut result = object.clone();
    for &field in fields {
        if let Some(value) = object.get(field).and_then(&convert) {
            result.insert(field, value);
        }
    }
    Value::Object(result)
}

/// `data` with its keycode numbers as names. A number that is not a whole
/// one has no name and stays.
pub fn serialize_fav_data(ty: FavoriteType, data: &Value, serialize: impl Fn(i64) -> String) -> Value {
    map_keycode_fields(ty, data, |value| match js::number(Some(value)) {
        Some(n) if js::is_integer(n) => Some(js::text(&serialize(n as i64))),
        _ => None,
    })
}

/// `data` with its keycode names as numbers; numbers stay, and so does a
/// text `deserialize` does not know, which makes the entry invalid.
pub fn deserialize_fav_data(
    ty: FavoriteType,
    data: &Value,
    deserialize: impl Fn(&str) -> Option<i64>,
) -> Value {
    map_keycode_fields(ty, data, |value| match value {
        Value::String(name) => deserialize(&name.to_string_lossy()).map(|code| js::num(code as f64)),
        _ => None,
    })
}
