// SPDX-License-Identifier: GPL-2.0-or-later
//! The `.vil` file of vial-gui (`src/shared/vil-compat.ts`): keycodes by
//! name, the keymap as nested arrays and the `uid` as a whole number.

use pipette_js_json::{JsString, Object, Value};
use pipette_keycodes::KeycodeTable;

use crate::js;
use crate::vial_gui_names::vial_gui_name;
use crate::vil_file::VilFile;
use crate::vil_macros::{VilDataError, numbers};

const BIGINT_UID_PLACEHOLDER: &str = "__BIGINT_UID__";
const KEY_OVERRIDE_ENABLED_BIT: i32 = 0x80;
const ALT_REPEAT_KEY_ENABLED_BIT: i32 = 0x08;
/// Widest QMK setting value.
const MAX_SETTING_WIDTH: usize = pipette_vial::MAX_SETTING_WIDTH;
/// Most keys or encoders an export writes; a keyboard has far fewer.
const MAX_EXPORT_CELLS: f64 = 1_000_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum VialGuiError {
    #[error("The uid is not a number")]
    Uid,
    #[error("The keyboard is too large to write")]
    TooLarge,
    #[error(transparent)]
    Data(#[from] VilDataError),
}

/// What the export takes from the keyboard the file is for.
#[derive(Clone, Debug, PartialEq)]
pub struct VilExportContext {
    pub rows: f64,
    pub cols: f64,
    pub layers: f64,
    pub encoder_count: f64,
    pub vial_protocol: f64,
    pub via_protocol: f64,
    /// Each macro as its JSON actions.
    pub macro_actions: Vec<Value>,
}

/// `BigInt(text).toString(radix)` for the whole numbers `BigInt` reads.
fn convert_radix(text: &str, out_radix: u32) -> Option<String> {
    let text = text.trim_matches(js::is_js_space);
    let prefixed = [("0x", 16), ("0X", 16), ("0o", 8), ("0O", 8), ("0b", 2), ("0B", 2)]
        .into_iter()
        .find_map(|(prefix, radix)| text.strip_prefix(prefix).map(|digits| (digits, radix)));
    let (negative, digits, radix) = match prefixed {
        Some((digits, radix)) => {
            if digits.is_empty() {
                return None;
            }
            (false, digits, radix)
        }
        None => {
            let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
            // A sign alone is not a number; the empty text is 0.
            if digits.is_empty() && !text.is_empty() {
                return None;
            }
            (text.starts_with('-'), digits, 10)
        }
    };
    // Little-endian digits of the value in the output radix.
    let mut out: Vec<u32> = Vec::new();
    for c in digits.chars() {
        let mut carry = c.to_digit(radix)?;
        for digit in &mut out {
            let value = *digit * radix + carry;
            *digit = value % out_radix;
            carry = value / out_radix;
        }
        while carry > 0 {
            out.push(carry % out_radix);
            carry /= out_radix;
        }
    }
    let mut result: String = out.iter().rev().filter_map(|&d| char::from_digit(d, out_radix)).collect();
    if result.is_empty() {
        result.push('0');
    } else if negative {
        result.insert(0, '-');
    }
    Some(result)
}

/// The decimal form of the whole number a `uid` text holds.
pub fn uid_to_decimal(uid: &str) -> Result<String, VialGuiError> {
    convert_radix(uid, 10).ok_or(VialGuiError::Uid)
}

/// `0x` and the uppercase hex digits of a decimal number.
pub fn uid_decimal_to_hex(decimal: &str) -> Result<String, VialGuiError> {
    let hex = convert_radix(decimal, 16).ok_or(VialGuiError::Uid)?;
    Ok(format!("0x{}", hex.to_uppercase()))
}

/// Whether two `uid` texts are different numbers.
pub fn uid_differs(a: &str, b: &str) -> Result<bool, VialGuiError> {
    Ok(uid_to_decimal(a)? != uid_to_decimal(b)?)
}

/// The `uid` of a vial-gui file, read from its text: `JSON.parse` would round
/// it. `0x0` when the text has none.
pub fn extract_uid_from_json(raw: &str) -> String {
    let digits = raw.match_indices("\"uid\"").find_map(|(at, key)| {
        let rest = raw[at + key.len()..].trim_start_matches(js::is_js_space);
        let rest = rest.strip_prefix(':')?.trim_start_matches(js::is_js_space);
        let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        (end > 0).then(|| &rest[..end])
    });
    digits.and_then(|d| uid_decimal_to_hex(d).ok()).unwrap_or_else(|| "0x0".to_owned())
}

/// `obj` as indented JSON with `uid`, a whole number in decimal, written as a
/// number at the place of `obj.uid` (the end when it has none).
pub fn stringify_with_big_int_uid(obj: &Object, uid: &str) -> String {
    let mut obj = obj.clone();
    obj.insert("uid", js::text(BIGINT_UID_PLACEHOLDER));
    js::pretty(&Value::Object(obj)).replacen(&format!("\"{BIGINT_UID_PLACEHOLDER}\""), uid, 1)
}

/// The name of a keycode of the file, which must be a whole number.
fn name_of(value: Option<&Value>, table: &KeycodeTable) -> Result<Value, VilDataError> {
    match value {
        Some(Value::Number(n)) if js::is_integer(*n) => Ok(js::text(&vial_gui_name(*n as i64, table))),
        _ => Err(VilDataError::Keycode),
    }
}

/// The counts below the number `limit`, as `for (let i = 0; i < limit; i++)`
/// makes them.
fn below(limit: f64) -> std::ops::Range<u32> {
    0..limit.ceil().clamp(0.0, MAX_EXPORT_CELLS) as u32
}

fn keymap_to_layout(
    keymap: &Object,
    context: &VilExportContext,
    table: &KeycodeTable,
) -> Result<Value, VialGuiError> {
    let cells = below(context.layers).len() as f64
        * below(context.rows).len().max(1) as f64
        * below(context.cols).len().max(1) as f64;
    if cells > MAX_EXPORT_CELLS {
        return Err(VialGuiError::TooLarge);
    }
    let layout = below(context.layers).map(|l| {
        let layer = below(context.rows).map(|r| {
            let row = below(context.cols).map(|c| match keymap.get(&format!("{l},{r},{c}")) {
                Some(code) => name_of(Some(code), table),
                None => Ok(js::num(-1.0)),
            });
            row.collect::<Result<Vec<_>, _>>().map(Value::Array)
        });
        layer.collect::<Result<Vec<_>, _>>().map(Value::Array)
    });
    Ok(Value::Array(layout.collect::<Result<Vec<_>, _>>()?))
}

fn encoder_to_vial_gui(
    encoders: &Object,
    context: &VilExportContext,
    table: &KeycodeTable,
) -> Result<Value, VialGuiError> {
    let cells = below(context.layers).len() as f64 * below(context.encoder_count).len().max(1) as f64;
    if cells > MAX_EXPORT_CELLS {
        return Err(VialGuiError::TooLarge);
    }
    let name = |key: String| match encoders.get(&key) {
        Some(code) => name_of(Some(code), table),
        None => Ok(js::text("KC_NO")),
    };
    let layers = below(context.layers).map(|l| {
        let layer = below(context.encoder_count)
            .map(|e| Ok(Value::Array(vec![name(format!("{l},{e},0"))?, name(format!("{l},{e},1"))?])));
        layer.collect::<Result<Vec<_>, VilDataError>>().map(Value::Array)
    });
    Ok(Value::Array(layers.collect::<Result<Vec<_>, _>>()?))
}

/// The entries of the list `key`, each turned into its vial-gui form.
fn map_entries(
    vil: &VilFile,
    key: &str,
    convert: impl Fn(&Value) -> Result<Value, VilDataError>,
) -> Result<Value, VilDataError> {
    let entries = js::array(vil.get(key)).ok_or(VilDataError::Entry)?;
    let entries = entries.iter().map(|entry| match entry {
        Value::Null => Err(VilDataError::Entry),
        entry => convert(entry),
    });
    Ok(Value::Array(entries.collect::<Result<_, _>>()?))
}

/// The keycode fields of `entry` as names, in an array.
fn names_tuple(entry: &Value, fields: &[&str], table: &KeycodeTable) -> Result<Vec<Value>, VilDataError> {
    fields.iter().map(|field| name_of(js::property(Some(entry), field), table)).collect()
}

/// `options` with its enabled bit set from `enabled`.
fn options_byte(entry: &Value, bit: i32) -> Value {
    let options = js::to_int32(js::to_number(js::property(Some(entry), "options")));
    let enabled = js::truthy(js::property(Some(entry), "enabled"));
    js::num(f64::from(if enabled { options | bit } else { options & !bit }))
}

fn qmk_settings_to_vial_gui(settings: Option<&Value>) -> Result<Value, VilDataError> {
    let mut result = Object::new();
    for (qsid, bytes) in js::entries(settings).ok_or(VilDataError::Entry)? {
        let length = js::length(Some(&bytes)).ok_or(VilDataError::Entry)?.min(MAX_SETTING_WIDTH);
        let value = (0..length).fold(0_i32, |value, i| {
            let byte = js::to_int32(js::to_number(js::element(Some(&bytes), i).as_ref()));
            value | ((byte & 0xff) << (i * 8))
        });
        // The bits, not the sign, are the value.
        result.insert(qsid, js::num(f64::from(value as u32)));
    }
    Ok(Value::Object(result))
}

/// The text of the vial-gui form of `vil`, with its keycodes named by
/// `table` ([`vial_gui_name`]). `context.macro_actions` are written as they
/// are ([`crate::macros::vial_gui_macro_value`] makes them).
pub fn vil_to_vial_gui_json(
    vil: &VilFile,
    context: &VilExportContext,
    table: &KeycodeTable,
) -> Result<String, VialGuiError> {
    let uid = uid_to_decimal(&vil.uid())?;
    let record = |key: &str| {
        let entries = js::entries(vil.get(key)).ok_or(VilDataError::Keycode)?;
        Ok::<Object, VilDataError>(entries.into_iter().collect())
    };
    let tap_dance = map_entries(vil, "tapDance", |e| {
        let mut tuple = names_tuple(e, &["onTap", "onHold", "onDoubleTap", "onTapHold"], table)?;
        // A missing array element is written `null`.
        tuple.push(js::property(Some(e), "tappingTerm").cloned().unwrap_or(Value::Null));
        Ok(Value::Array(tuple))
    })?;
    let combo = map_entries(vil, "combo", |e| {
        Ok(Value::Array(names_tuple(e, &["key1", "key2", "key3", "key4", "output"], table)?))
    })?;
    let key_override = map_entries(vil, "keyOverride", |e| {
        let get = |field: &str| js::property(Some(e), field).cloned();
        Ok(Value::Object(js::object([
            ("trigger", Some(name_of(js::property(Some(e), "triggerKey"), table)?)),
            ("replacement", Some(name_of(js::property(Some(e), "replacementKey"), table)?)),
            ("layers", get("layers")),
            ("trigger_mods", get("triggerMods")),
            ("negative_mod_mask", get("negativeMods")),
            ("suppressed_mods", get("suppressedMods")),
            ("options", Some(options_byte(e, KEY_OVERRIDE_ENABLED_BIT))),
        ])))
    })?;
    let alt_repeat_key = map_entries(vil, "altRepeatKey", |e| {
        Ok(Value::Object(js::object([
            ("keycode", Some(name_of(js::property(Some(e), "lastKey"), table)?)),
            ("alt_keycode", Some(name_of(js::property(Some(e), "altKey"), table)?)),
            ("allowed_mods", js::property(Some(e), "allowedMods").cloned()),
            ("options", Some(options_byte(e, ALT_REPEAT_KEY_ENABLED_BIT))),
        ])))
    })?;
    let object = js::object([
        ("version", Some(js::num(1.0))),
        ("uid", Some(js::text(BIGINT_UID_PLACEHOLDER))),
        ("layout", Some(keymap_to_layout(&record("keymap")?, context, table)?)),
        ("encoder_layout", Some(encoder_to_vial_gui(&record("encoderLayout")?, context, table)?)),
        ("layout_options", vil.get("layoutOptions").cloned()),
        ("macro", Some(Value::Array(context.macro_actions.clone()))),
        ("vial_protocol", Some(js::num(context.vial_protocol))),
        ("via_protocol", Some(js::num(context.via_protocol))),
        ("tap_dance", Some(tap_dance)),
        ("combo", Some(combo)),
        ("key_override", Some(key_override)),
        ("alt_repeat_key", Some(alt_repeat_key)),
        ("settings", Some(qmk_settings_to_vial_gui(vil.get("qmkSettings"))?)),
    ]);
    Ok(stringify_with_big_int_uid(&object, &uid))
}

/// Whether `data` has the shape of a vial-gui file.
pub fn is_vial_gui_file(data: &Value) -> bool {
    let Some(data) = data.as_object() else { return false };
    js::array(data.get("layout")).is_some() && data.contains_key("version")
}

// --- Import ---

/// A keycode name as its number; anything else stays as it is.
fn to_keycode(value: Option<Value>, table: &KeycodeTable) -> Option<Value> {
    match value {
        Some(Value::String(name)) => Some(js::num(table.deserialize(&name.to_string_lossy()) as f64)),
        other => other,
    }
}

fn insert(object: &mut Object, key: &str, value: Option<Value>) {
    if let Some(value) = value {
        object.insert(key, value);
    }
}

/// `value.length`, which throws for `undefined` and `null`.
fn len_of(value: Option<&Value>) -> Result<usize, VilDataError> {
    js::length(value).ok_or(VilDataError::Keycode)
}

fn layout_to_keymap(layout: Option<&Value>, table: &KeycodeTable) -> Result<Value, VilDataError> {
    let mut keymap = Object::new();
    for l in 0..len_of(layout)? {
        let layer = js::element(layout, l);
        for r in 0..len_of(layer.as_ref())? {
            let row = js::element(layer.as_ref(), r);
            for c in 0..len_of(row.as_ref())? {
                let value = js::element(row.as_ref(), c);
                if value == Some(js::num(-1.0)) {
                    continue;
                }
                insert(&mut keymap, &format!("{l},{r},{c}"), to_keycode(value, table));
            }
        }
    }
    Ok(Value::Object(keymap))
}

fn vial_gui_to_encoder(encoders: Option<&Value>, table: &KeycodeTable) -> Result<Value, VilDataError> {
    let mut result = Object::new();
    for l in 0..len_of(encoders)? {
        let layer = js::element(encoders, l);
        for e in 0..len_of(layer.as_ref())? {
            let pair = js::element(layer.as_ref(), e);
            if len_of(pair.as_ref())? < 2 {
                continue;
            }
            for direction in 0..2 {
                let value = js::element(pair.as_ref(), direction);
                if value != Some(js::num(-1.0)) {
                    insert(&mut result, &format!("{l},{e},{direction}"), to_keycode(value, table));
                }
            }
        }
    }
    Ok(Value::Object(result))
}

/// The entries of the vial-gui list `value`, converted; `[]` when the file
/// has none.
fn import_entries(value: Option<&Value>, convert: impl Fn(&Value) -> Object) -> Result<Value, VilDataError> {
    let Some(value) = value.filter(|v| v.is_truthy()) else { return Ok(Value::Array(Vec::new())) };
    let entries = js::array(Some(value)).ok_or(VilDataError::Entry)?;
    let entries = entries.iter().map(|entry| match entry {
        Value::Null => Err(VilDataError::Entry),
        entry => Ok(Value::Object(convert(entry))),
    });
    Ok(Value::Array(entries.collect::<Result<_, _>>()?))
}

/// An object of the keycodes at the positions of a vial-gui tuple.
fn tuple_fields(entry: &Value, fields: &[&str], table: &KeycodeTable) -> Object {
    let mut object = Object::new();
    for (i, field) in fields.iter().enumerate() {
        insert(&mut object, field, to_keycode(js::element(Some(entry), i), table));
    }
    object
}

/// `value ?? fallback`.
fn or_number(value: Option<&Value>, fallback: f64) -> Value {
    value.filter(|v| **v != Value::Null).cloned().unwrap_or_else(|| js::num(fallback))
}

/// The options of a vial-gui entry as `options` and `enabled`.
fn split_options(object: &mut Object, entry: &Value, bit: i32) {
    let raw = or_number(js::property(Some(entry), "options"), 0.0);
    let raw = js::to_int32(js::to_number(Some(&raw)));
    object.insert("options", js::num(f64::from(raw & !bit)));
    object.insert("enabled", Value::Bool(raw & bit != 0));
}

/// The number a setting of a vial-gui file stands for. A 4-byte value with its
/// top bit set can be written as the negative number of the same bits.
pub(crate) fn vial_gui_setting(qsid: &str, value: &Value) -> Value {
    let id = js::to_uint32(js::string_to_number(qsid)) as u16;
    match js::number(Some(value)) {
        Some(n)
            if pipette_vial::qmk_setting_width(id) == 4
                && js::is_integer(n)
                && (f64::from(i32::MIN)..0.0).contains(&n) =>
        {
            js::num(f64::from(js::to_uint32(n)))
        }
        _ => value.clone(),
    }
}

fn vial_gui_to_qmk_settings(settings: Option<&Value>) -> Value {
    let mut result = Object::new();
    for (qsid, value) in js::entries(settings).unwrap_or_default() {
        let value = vial_gui_setting(&qsid.to_string_lossy(), &value);
        let bytes = if value == js::num(0.0) {
            vec![0.0]
        } else {
            let mut v = js::to_number(Some(&value));
            let mut bytes = Vec::new();
            while v > 0.0 {
                bytes.push(f64::from(js::to_int32(v) & 0xff));
                v = f64::from(js::to_uint32(v) >> 8);
            }
            bytes
        };
        // A value takes every byte of its setting, the zeros included.
        let mut bytes = bytes;
        if !bytes.is_empty() {
            let id = js::string_to_number(&qsid.to_string_lossy());
            let width = pipette_vial::qmk_setting_width(js::to_uint32(id) as u16);
            bytes.resize(bytes.len().max(width), 0.0);
        }
        result.insert(qsid, numbers(&bytes));
    }
    Value::Object(result)
}

/// The keyboard file of a parsed vial-gui file, whose text is `raw` and
/// whose macros are `macro_buffer`. Keycode names are read by `table`.
pub fn vial_gui_to_vil(
    data: &Object,
    raw: &str,
    macro_buffer: &[f64],
    table: &KeycodeTable,
) -> Result<VilFile, VilDataError> {
    let truthy = |key: &str| data.get(key).filter(|v| v.is_truthy());
    let encoders = match truthy("encoder_layout") {
        Some(encoders) => vial_gui_to_encoder(Some(encoders), table)?,
        None => Value::Object(Object::new()),
    };
    let tap_dance = import_entries(data.get("tap_dance"), |e| {
        let mut object = tuple_fields(e, &["onTap", "onHold", "onDoubleTap", "onTapHold"], table);
        insert(&mut object, "tappingTerm", js::element(Some(e), 4));
        object
    })?;
    let combo = import_entries(data.get("combo"), |e| {
        tuple_fields(e, &["key1", "key2", "key3", "key4", "output"], table)
    })?;
    let key_override = import_entries(data.get("key_override"), |e| {
        let get = |field: &str| js::property(Some(e), field);
        let mut object = Object::new();
        insert(&mut object, "triggerKey", to_keycode(get("trigger").cloned(), table));
        insert(&mut object, "replacementKey", to_keycode(get("replacement").cloned(), table));
        object.insert("layers", or_number(get("layers"), 65535.0));
        object.insert("triggerMods", or_number(get("trigger_mods"), 0.0));
        object.insert("negativeMods", or_number(get("negative_mod_mask"), 0.0));
        object.insert("suppressedMods", or_number(get("suppressed_mods"), 0.0));
        split_options(&mut object, e, KEY_OVERRIDE_ENABLED_BIT);
        object
    })?;
    let alt_repeat_key = import_entries(data.get("alt_repeat_key"), |e| {
        let get = |field: &str| js::property(Some(e), field);
        let mut object = Object::new();
        insert(&mut object, "lastKey", to_keycode(get("keycode").cloned(), table));
        insert(&mut object, "altKey", to_keycode(get("alt_keycode").cloned(), table));
        object.insert("allowedMods", or_number(get("allowed_mods"), 0.0));
        split_options(&mut object, e, ALT_REPEAT_KEY_ENABLED_BIT);
        object
    })?;
    let uid = JsString::from(extract_uid_from_json(raw));
    Ok(VilFile::from_object(js::object([
        ("uid", Some(Value::String(uid))),
        ("keymap", Some(layout_to_keymap(data.get("layout"), table)?)),
        ("encoderLayout", Some(encoders)),
        ("macros", Some(numbers(macro_buffer))),
        ("layoutOptions", Some(or_number(data.get("layout_options"), 0.0))),
        ("tapDance", Some(tap_dance)),
        ("combo", Some(combo)),
        ("keyOverride", Some(key_override)),
        ("altRepeatKey", Some(alt_repeat_key)),
        ("qmkSettings", Some(vial_gui_to_qmk_settings(truthy("settings")))),
    ])))
}
