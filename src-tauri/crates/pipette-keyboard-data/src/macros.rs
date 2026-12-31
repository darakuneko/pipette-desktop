// SPDX-License-Identifier: GPL-2.0-or-later
//! Macros as actions, as device bytes and as the JSON that names them
//! (`src/shared/macro.ts`).
//!
//! A macro buffer holds JavaScript numbers. They are bytes, except in files
//! written with a delay above the format's maximum, which hold the overflowed
//! number as it is.

use std::collections::HashSet;

use pipette_js_json::{JsString, Value};
use pipette_keycodes::{KeycodeTable, is_macro_keycode_number};

use crate::js;

const SS_QMK_PREFIX: f64 = 1.0;
const SS_TAP_CODE: f64 = 1.0;
const SS_DOWN_CODE: f64 = 2.0;
const SS_UP_CODE: f64 = 3.0;
const SS_DELAY_CODE: f64 = 4.0;
const VIAL_MACRO_EXT_TAP: f64 = 5.0;
const VIAL_MACRO_EXT_DOWN: f64 = 6.0;
const VIAL_MACRO_EXT_UP: f64 = 7.0;
const VIAL_PROTOCOL_ADVANCED_MACROS: f64 = 2.0;

/// The longest delay offered for a macro, as in vial-gui (64 s).
pub const MAX_MACRO_DELAY_MS: u32 = 64000;

/// The longest delay the macro format can hold: two bytes of up to 254 each,
/// stored plus one.
const MAX_STORED_DELAY_MS: f64 = (254 + 254 * 255) as f64;

/// Whether a macro of this Vial protocol has 2-byte keycodes and delays.
fn is_advanced(vial_protocol: f64) -> bool {
    vial_protocol >= VIAL_PROTOCOL_ADVANCED_MACROS
}

/// The keycodes of an empty key and of a transparent one, which the macro
/// editor's key picker treats apart.
pub const KC_NO: i64 = 0;
pub const KC_TRNS: i64 = 1;

/// One step of a macro.
#[derive(Clone, Debug, PartialEq)]
pub enum MacroAction {
    Text(JsString),
    Tap(Vec<i64>),
    Down(Vec<i64>),
    Up(Vec<i64>),
    Delay(f64),
}

#[derive(Clone, Copy, PartialEq)]
enum Press {
    Tap,
    Down,
    Up,
}

impl Press {
    fn action(self, keycodes: Vec<i64>) -> MacroAction {
        match self {
            Press::Tap => MacroAction::Tap(keycodes),
            Press::Down => MacroAction::Down(keycodes),
            Press::Up => MacroAction::Up(keycodes),
        }
    }

    /// The action code of a 1-byte and of a 2-byte keycode.
    fn codes(self) -> (f64, f64) {
        match self {
            Press::Tap => (SS_TAP_CODE, VIAL_MACRO_EXT_TAP),
            Press::Down => (SS_DOWN_CODE, VIAL_MACRO_EXT_DOWN),
            Press::Up => (SS_UP_CODE, VIAL_MACRO_EXT_UP),
        }
    }

    fn from_byte(code: f64) -> Option<Press> {
        [Press::Tap, Press::Down, Press::Up].into_iter().find(|p| p.codes().0 == code)
    }

    fn from_ext_byte(code: f64) -> Option<Press> {
        [Press::Tap, Press::Down, Press::Up].into_iter().find(|p| p.codes().1 == code)
    }
}

impl MacroAction {
    /// The keycodes of a tap, down or up.
    pub fn keycodes(&self) -> Option<&[i64]> {
        match self {
            MacroAction::Tap(k) | MacroAction::Down(k) | MacroAction::Up(k) => Some(k),
            MacroAction::Text(_) | MacroAction::Delay(_) => None,
        }
    }

    /// The `type` of the action in the macro JSON.
    pub fn tag(&self) -> &'static str {
        match self {
            MacroAction::Text(_) => "text",
            MacroAction::Tap(_) => "tap",
            MacroAction::Down(_) => "down",
            MacroAction::Up(_) => "up",
            MacroAction::Delay(_) => "delay",
        }
    }

    fn press(&self) -> Option<(Press, &[i64])> {
        match self {
            MacroAction::Tap(k) => Some((Press::Tap, k)),
            MacroAction::Down(k) => Some((Press::Down, k)),
            MacroAction::Up(k) => Some((Press::Up, k)),
            MacroAction::Text(_) | MacroAction::Delay(_) => None,
        }
    }

    pub(crate) fn with_keycodes(&self, keycodes: Vec<i64>) -> MacroAction {
        match self.press() {
            Some((press, _)) => press.action(keycodes),
            None => self.clone(),
        }
    }
}

/// The numbers of a macro buffer read from a keyboard.
pub fn buffer_from_bytes(bytes: &[u8]) -> Vec<f64> {
    bytes.iter().map(|&b| f64::from(b)).collect()
}

/// The bytes a write of `buffer` puts on the keyboard.
pub fn buffer_to_bytes(buffer: &[f64]) -> Vec<u8> {
    buffer.iter().map(|&n| js::to_byte(n)).collect()
}

/// Whether `text` holds only printable ASCII characters (0x20-0x7E).
pub fn is_valid_macro_text(text: &JsString) -> bool {
    text.utf16_units().iter().all(|u| (0x20..=0x7e).contains(u))
}

/// Whether a macro on a `vial_protocol` keyboard can hold every keycode of
/// `actions`. For actions a person typed or imported.
pub fn macro_keycodes_fit(actions: &[MacroAction], vial_protocol: i32) -> bool {
    actions.iter().all(|action| {
        action.keycodes().is_none_or(|k| k.iter().all(|&kc| is_macro_keycode_number(kc, vial_protocol)))
    })
}

// --- Deserialization ---

/// Whether `value` names a keycode that `table` does not know and so reads as
/// KC_NO.
fn has_unknown_keycode_name(value: &Value, table: &KeycodeTable) -> bool {
    let stands_for_no_key = |name: &str| {
        let zeros = |digits: &str| !digits.is_empty() && digits.bytes().all(|b| b == b'0');
        name == "KC_NO" || zeros(name) || name.strip_prefix("0x").is_some_and(zeros)
    };
    let Value::Array(items) = value else { return false };
    items.iter().any(|item| {
        let Value::Array(parts) = item else { return false };
        let is_press =
            matches!(js::string(parts.first()).and_then(|t| t.as_str()), Some("tap" | "down" | "up"));
        is_press
            && parts[1..].iter().any(|name| match name {
                Value::String(name) => {
                    let name = name.to_string_lossy();
                    table.deserialize(&name) == 0 && !stands_for_no_key(&name)
                }
                _ => false,
            })
    })
}

/// Splits a NUL-separated buffer into the bytes of each macro, stopping at
/// `macro_count` so that trailing padding is not read as empty macros.
pub fn split_macro_buffer(buffer: &[f64], macro_count: usize) -> Vec<Vec<f64>> {
    let mut macros = Vec::new();
    let mut current = Vec::new();
    for &byte in buffer {
        if byte == 0.0 {
            macros.push(std::mem::take(&mut current));
            if macros.len() >= macro_count {
                break;
            }
        } else {
            current.push(byte);
        }
    }
    if !current.is_empty() && macros.len() < macro_count {
        macros.push(current);
    }
    macros
}

/// The characters from `*i` up to the next byte `stop` accepts.
fn read_text(data: &[f64], i: &mut usize, stop: impl Fn(f64) -> bool) -> Option<MacroAction> {
    let mut units = Vec::new();
    while *i < data.len() && !stop(data[*i]) {
        units.push(js::to_uint32(data[*i]) as u16);
        *i += 1;
    }
    (!units.is_empty()).then(|| MacroAction::Text(JsString::from_utf16(units)))
}

fn deserialize_v1(data: &[f64]) -> Vec<MacroAction> {
    let mut actions = Vec::new();
    let mut i = 0;
    while i < data.len() {
        let byte = data[i];
        if let Some(press) = Press::from_byte(byte) {
            let mut keycodes = Vec::new();
            while i < data.len() && data[i] == byte {
                i += 1;
                if i < data.len() {
                    keycodes.push(data[i] as i64);
                    i += 1;
                }
            }
            actions.push(press.action(keycodes));
        } else {
            actions.extend(read_text(data, &mut i, |b| Press::from_byte(b).is_some()));
        }
    }
    actions
}

/// Appends `keycode` to the last action when it is of the same kind.
fn push_or_merge(actions: &mut Vec<MacroAction>, press: Press, keycode: i64) {
    match (actions.last_mut(), press) {
        (Some(MacroAction::Tap(k)), Press::Tap)
        | (Some(MacroAction::Down(k)), Press::Down)
        | (Some(MacroAction::Up(k)), Press::Up) => k.push(keycode),
        _ => actions.push(press.action(vec![keycode])),
    }
}

fn deserialize_v2(data: &[f64]) -> Vec<MacroAction> {
    let mut actions = Vec::new();
    let mut i = 0;
    while i < data.len() {
        if data[i] != SS_QMK_PREFIX {
            actions.extend(read_text(data, &mut i, |b| b == SS_QMK_PREFIX));
            continue;
        }
        let Some(&code) = data.get(i + 1) else {
            // A lone prefix at the end.
            i += 1;
            continue;
        };
        i += 2;
        if let Some(press) = Press::from_byte(code) {
            if let Some(&keycode) = data.get(i) {
                push_or_merge(&mut actions, press, keycode as i64);
                i += 1;
            }
        } else if let Some(press) = Press::from_ext_byte(code) {
            let (Some(&low), Some(&high)) = (data.get(i), data.get(i + 1)) else { break };
            let mut keycode = js::to_int32(low) | (js::to_int32(high) << 8);
            // QMK stores `xx << 8` as 0xFFxx.
            if keycode > 0xff00 {
                keycode = (keycode & 0xff) << 8;
            }
            push_or_merge(&mut actions, press, i64::from(keycode));
            i += 2;
        } else if code == SS_DELAY_CODE {
            let (Some(&low), Some(&high)) = (data.get(i), data.get(i + 1)) else { break };
            actions.push(MacroAction::Delay((low - 1.0) + (high - 1.0) * 255.0));
            i += 2;
        }
    }
    actions
}

/// The actions of one macro's bytes, in the format of the protocol.
pub fn deserialize_macro(data: &[f64], vial_protocol: f64) -> Vec<MacroAction> {
    if is_advanced(vial_protocol) { deserialize_v2(data) } else { deserialize_v1(data) }
}

/// Every macro of a device buffer.
pub fn deserialize_all_macros(
    buffer: &[f64],
    vial_protocol: f64,
    macro_count: usize,
) -> Vec<Vec<MacroAction>> {
    split_macro_buffer(buffer, macro_count).iter().map(|m| deserialize_macro(m, vial_protocol)).collect()
}

// --- Serialization ---

/// `actions` as a `vial_protocol` keyboard holds them, without what has no
/// bytes in the format. A 0 byte ends the macro, so KC_NO and a delay above
/// the maximum are not written.
pub fn storable_macro(actions: &[MacroAction], vial_protocol: f64) -> Vec<MacroAction> {
    let v2 = is_advanced(vial_protocol);
    actions
        .iter()
        .filter_map(|action| match action {
            MacroAction::Text(text) => {
                (!text.is_empty() && is_valid_macro_text(text)).then(|| action.clone())
            }
            MacroAction::Delay(delay) => v2.then(|| MacroAction::Delay(delay.min(MAX_STORED_DELAY_MS))),
            MacroAction::Tap(k) | MacroAction::Down(k) | MacroAction::Up(k) => {
                // A v1 keycode is one byte.
                let keycodes: Vec<i64> =
                    k.iter().map(|&kc| if v2 { kc } else { kc & 0xff }).filter(|&kc| kc != 0).collect();
                (!keycodes.is_empty()).then(|| action.with_keycodes(keycodes))
            }
        })
        .collect()
}

/// The numbers of one action as it is; [`serialize_macro`] passes only those
/// of [`storable_macro`].
pub fn serialize_action(action: &MacroAction, vial_protocol: f64) -> Vec<f64> {
    let v2 = is_advanced(vial_protocol);
    match action {
        MacroAction::Text(text) => buffer_from_bytes(text.to_string_lossy().as_bytes()),
        MacroAction::Delay(delay) => {
            vec![SS_QMK_PREFIX, SS_DELAY_CODE, (delay % 255.0) + 1.0, (delay / 255.0).floor() + 1.0]
        }
        MacroAction::Tap(_) | MacroAction::Down(_) | MacroAction::Up(_) => {
            let mut bytes = Vec::new();
            let Some((press, keycodes)) = action.press() else { return bytes };
            let (code, ext_code) = press.codes();
            for &keycode in keycodes {
                if v2 {
                    bytes.push(SS_QMK_PREFIX);
                }
                if keycode < 256 {
                    bytes.extend([code, keycode as f64]);
                } else {
                    let mut encoded = js::to_int32(keycode as f64);
                    if encoded & 0xff == 0 {
                        encoded = 0xff00 | (encoded >> 8);
                    }
                    bytes.extend([ext_code, f64::from(encoded & 0xff), f64::from((encoded >> 8) & 0xff)]);
                }
            }
            bytes
        }
    }
}

/// One macro, without its terminating 0. A number above 16 bits is written as
/// its low 16 bits, which is how stored files hold it: new actions with one
/// are not to be written.
pub fn serialize_macro(actions: &[MacroAction], vial_protocol: f64) -> Vec<f64> {
    storable_macro(actions, vial_protocol)
        .iter()
        .flat_map(|action| serialize_action(action, vial_protocol))
        .collect()
}

/// All macros as a NUL-separated buffer.
pub fn serialize_all_macros(macros: &[Vec<MacroAction>], vial_protocol: f64) -> Vec<f64> {
    let mut buffer = Vec::new();
    for actions in macros {
        buffer.extend(serialize_macro(actions, vial_protocol));
        buffer.push(0.0);
    }
    buffer
}

/// `actions` without the text, tap, down and up actions that are empty.
fn without_empty_actions(actions: &[MacroAction]) -> Vec<MacroAction> {
    let empty = |action: &MacroAction| match action {
        MacroAction::Text(text) => text.is_empty(),
        MacroAction::Delay(_) => false,
        MacroAction::Tap(k) | MacroAction::Down(k) | MacroAction::Up(k) => k.is_empty(),
    };
    actions.iter().filter(|action| !empty(action)).cloned().collect()
}

/// Whether the actions that `bytes` read as stand for every one of them. A
/// macro with more, such as an unknown control sequence, cannot be edited
/// without losing it.
pub fn macro_shows_all(bytes: &[f64], vial_protocol: f64) -> bool {
    let written: Vec<f64> = deserialize_macro(bytes, vial_protocol)
        .iter()
        .flat_map(|action| match action {
            // Text is read one byte to a UTF-16 unit.
            MacroAction::Text(text) => text.utf16_units().into_iter().map(f64::from).collect(),
            _ => serialize_action(action, vial_protocol),
        })
        .collect();
    written == bytes
}

/// Whether the macro bytes `bytes` read as `actions`, empty actions aside.
pub(crate) fn macro_reads_as(bytes: &[f64], actions: &[MacroAction], vial_protocol: f64) -> bool {
    without_empty_actions(&deserialize_macro(bytes, vial_protocol)) == without_empty_actions(actions)
}

/// `macros` as a NUL-separated buffer to replace `stored`. A macro whose bytes
/// in `stored` read as its actions keeps those bytes: they can hold what no
/// action stands for, such as an unknown control sequence, and text that
/// [`storable_macro`] leaves out. A macro in `cleared` keeps none, though bytes
/// that no action stands for read as no actions.
pub fn serialize_macros_over(
    stored: &[f64],
    macros: &[Vec<MacroAction>],
    vial_protocol: f64,
    cleared: &HashSet<usize>,
) -> Vec<f64> {
    let old = split_macro_buffer(stored, macros.len());
    let mut buffer = Vec::new();
    for (index, actions) in macros.iter().enumerate() {
        match old.get(index) {
            Some(bytes) if !cleared.contains(&index) && macro_reads_as(bytes, actions, vial_protocol) => {
                buffer.extend_from_slice(bytes);
            }
            _ => buffer.extend(serialize_macro(actions, vial_protocol)),
        }
        buffer.push(0.0);
    }
    buffer
}

/// `macros` as the buffer `written` holds them: the actions that a macro's
/// bytes read as, and [`storable_macro`] of the others.
pub fn held_macros(
    written: &[f64],
    macros: &[Vec<MacroAction>],
    vial_protocol: f64,
) -> Vec<Vec<MacroAction>> {
    let split = split_macro_buffer(written, macros.len());
    macros
        .iter()
        .enumerate()
        .map(|(index, actions)| {
            let content = without_empty_actions(actions);
            let bytes = split.get(index).map(Vec::as_slice).unwrap_or_default();
            if macro_reads_as(bytes, &content, vial_protocol) {
                content
            } else {
                storable_macro(actions, vial_protocol)
            }
        })
        .collect()
}

// --- JSON ---

/// The actions as `[["text","Hello"],["tap","KC_A"],["delay",500]]`, with
/// the keycodes named by `name`.
fn actions_value(actions: &[MacroAction], name: impl Fn(i64) -> String) -> Value {
    let items = actions.iter().map(|action| {
        let mut item = vec![js::text(action.tag())];
        match action {
            MacroAction::Text(text) => item.push(Value::String(text.clone())),
            MacroAction::Delay(delay) => item.push(js::num(*delay)),
            MacroAction::Tap(k) | MacroAction::Down(k) | MacroAction::Up(k) => {
                item.extend(k.iter().map(|&kc| js::text(&name(kc))));
            }
        }
        Value::Array(item)
    });
    Value::Array(items.collect())
}

/// The actions as macro JSON with the keycode names of `table`.
pub fn macro_actions_to_value(actions: &[MacroAction], table: &KeycodeTable) -> Value {
    actions_value(actions, |code| table.serialize(code))
}

/// The compact JSON text of [`macro_actions_to_value`].
pub fn macro_actions_to_json(actions: &[MacroAction], table: &KeycodeTable) -> String {
    pipette_js_json::stringify(&macro_actions_to_value(actions, table))
}

/// The actions of a parsed macro JSON value, or `None` when it has another
/// structure.
pub fn macro_actions_from_value(value: &Value, table: &KeycodeTable) -> Option<Vec<MacroAction>> {
    let Value::Array(items) = value else { return None };
    let mut actions = Vec::with_capacity(items.len());
    for item in items {
        let Value::Array(parts) = item else { return None };
        let tag = js::string(parts.first())?.as_str()?;
        let action = match tag {
            "text" => {
                let [_, Value::String(text)] = parts.as_slice() else { return None };
                if !is_valid_macro_text(text) {
                    return None;
                }
                MacroAction::Text(text.clone())
            }
            "tap" | "down" | "up" => {
                let keycodes = parts[1..]
                    .iter()
                    .map(|name| match name {
                        Value::String(s) => Some(table.deserialize(&s.to_string_lossy())),
                        _ => None,
                    })
                    .collect::<Option<Vec<_>>>()?;
                match tag {
                    "tap" => MacroAction::Tap(keycodes),
                    "down" => MacroAction::Down(keycodes),
                    _ => MacroAction::Up(keycodes),
                }
            }
            "delay" => {
                let [_, Value::Number(delay)] = parts.as_slice() else { return None };
                if !js::is_integer(*delay) || *delay < 0.0 {
                    return None;
                }
                MacroAction::Delay(*delay)
            }
            _ => return None,
        };
        actions.push(action);
    }
    Some(actions)
}

/// [`macro_actions_from_value`] of a JSON text.
pub fn json_to_macro_actions(json: &str, table: &KeycodeTable) -> Option<Vec<MacroAction>> {
    macro_actions_from_value(&pipette_js_json::parse(json).ok()?, table)
}

/// The actions of each macro of a stored file. `macro_json` names them; a macro
/// that cannot be read from it in full, such as one with an unknown keycode
/// name or a control character in its text, is read from the file's bytes
/// `macros` where the file has them.
pub fn macros_of_file(
    macro_json: &[Value],
    macros: &[f64],
    vial_protocol: f64,
    table: &KeycodeTable,
) -> Vec<Vec<MacroAction>> {
    let split = split_macro_buffer(macros, macro_json.len());
    macro_json
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let actions = macro_actions_from_value(value, table);
            match (actions, split.get(index)) {
                (Some(actions), _) if !has_unknown_keycode_name(value, table) => actions,
                (_, Some(bytes)) => deserialize_macro(bytes, vial_protocol),
                (actions, None) => actions.unwrap_or_default(),
            }
        })
        .collect()
}

/// The actions a person typed or imported as `json`, or `None` when it is
/// not macro JSON, has an unknown keycode name, or has a keycode a
/// `vial_protocol` macro cannot hold.
pub fn parse_macro_input(json: &str, vial_protocol: i32, table: &KeycodeTable) -> Option<Vec<MacroAction>> {
    let value = pipette_js_json::parse(json).ok()?;
    let actions = macro_actions_from_value(&value, table)?;
    (!has_unknown_keycode_name(&value, table) && macro_keycodes_fit(&actions, vial_protocol))
        .then_some(actions)
}

// --- Editor helpers ---

/// `actions` without the key actions that have no key.
pub fn normalize_macro_actions(actions: &[MacroAction]) -> Vec<MacroAction> {
    actions.iter().filter(|a| a.keycodes().is_none_or(|k| !k.is_empty())).cloned().collect()
}

/// [`normalize_macro_actions`] of each macro.
pub fn normalize_macros(macros: &[Vec<MacroAction>]) -> Vec<Vec<MacroAction>> {
    macros.iter().map(|m| normalize_macro_actions(m)).collect()
}

/// The macros of a device buffer, `count` of them at least.
pub fn parse_macro_buffer(buffer: &[f64], vial_protocol: f64, count: usize) -> Vec<Vec<MacroAction>> {
    let mut parsed = deserialize_all_macros(buffer, vial_protocol, count);
    while parsed.len() < count {
        parsed.push(Vec::new());
    }
    parsed
}

/// `buffer` at exactly `size` numbers: padded with 0 when shorter, cut when
/// longer, with a 0 at its end so that playback stops there.
pub fn pad_macro_buffer(buffer: &[f64], size: usize) -> Vec<f64> {
    let mut padded = buffer.to_vec();
    padded.resize(size, 0.0);
    if buffer.len() > size
        && let Some(last) = padded.last_mut()
    {
        *last = 0.0;
    }
    padded
}
