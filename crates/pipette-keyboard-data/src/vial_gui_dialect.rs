// SPDX-License-Identifier: GPL-2.0-or-later
//! How the keycodes and macros of a vial-gui `.vil` file differ from
//! Pipette's (`src/shared/vial-gui-dialect.ts`): the names vial-gui does not
//! know, keycodes written in hexadecimal, and macro text that Pipette's
//! macros do not hold.

use pipette_js_json::{JsString, Object, Value};
use pipette_keycodes::{KeycodeTable, keycodes_differ};

use crate::apply::{Place, SkipReason, Skipped};
use crate::js;
use crate::macros::is_valid_macro_text;
use crate::vial_gui_names::vial_gui_name;
use crate::vil_protocol::converted;

/// The place of a keycode by its indices in the file.
type PlaceAt<'a> = &'a dyn Fn(&[u32]) -> Place;

/// The actions of a macro whose arguments are keycodes.
const KEY_ACTIONS: [&str; 3] = ["tap", "down", "up"];

/// `macro` with each argument of a tap, down or up action put through
/// `change`.
fn map_macro_keycodes(actions: &Value, change: &mut impl FnMut(&Value) -> Value) -> Value {
    let Value::Array(items) = actions else { return actions.clone() };
    let items = items.iter().map(|action| match action {
        Value::Array(parts)
            if js::string(parts.first()).is_some_and(|tag| KEY_ACTIONS.iter().any(|&a| *tag == *a)) =>
        {
            let arguments = parts.iter().skip(1).map(&mut *change);
            Value::Array(parts.iter().take(1).cloned().chain(arguments).collect())
        }
        other => other.clone(),
    });
    Value::Array(items.collect())
}

/// Macro JSON with its keycodes named so that vial-gui reads them: a name it
/// does not know is written in hexadecimal. `table` names the keycodes.
pub(crate) fn vial_gui_macro(actions: &Value, table: &KeycodeTable) -> Value {
    map_macro_keycodes(actions, &mut |name| {
        let Value::String(text) = name else { return name.clone() };
        let code = table.deserialize(&text.to_string_lossy());
        let written = vial_gui_name(code, table);
        if written == table.serialize(code) { name.clone() } else { js::text(&written) }
    })
}

/// The number of a text such as `0x5c00`.
fn hex_number(value: &Value) -> Option<i64> {
    let Value::String(text) = value else { return None };
    let text = text.as_str()?;
    let digits = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X"))?;
    let hex = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_hexdigit());
    // Not a keycode: left for the reader of the file to refuse.
    hex.then(|| i64::from_str_radix(digits, 16).ok().filter(|&n| n <= 0xffff)).flatten()
}

/// The protocols of a conversion, and whether a key has been missing in the
/// one converted to.
struct HexKeycodes {
    from: i32,
    to: i32,
    missing: bool,
}

impl HexKeycodes {
    /// `value` with every hexadecimal keycode in it as the same key of `to`;
    /// KC_NO where `to` lacks it.
    fn change(&mut self, value: &Value) -> Value {
        match value {
            Value::Array(items) => Value::Array(items.iter().map(|v| self.change(v)).collect()),
            value => match hex_number(value) {
                Some(code) => {
                    let new = converted(code, self.from, self.to);
                    self.missing |= new.is_none();
                    js::text(&format!("0x{:x}", new.unwrap_or(0)))
                }
                None => value.clone(),
            },
        }
    }

    /// `change` of `value`, reporting `place` when a key of it is missing.
    fn change_at(
        &mut self,
        value: &Value,
        place: Place,
        reason: SkipReason,
        lost: &mut Vec<Skipped>,
    ) -> Value {
        self.missing = false;
        let changed = self.change(value);
        if self.missing {
            lost.push(Skipped::new(place, reason));
        }
        changed
    }

    /// The keycodes `depth` arrays down, each with the indices it is at.
    fn change_each(
        &mut self,
        value: &Value,
        indices: &mut Vec<u32>,
        depth: usize,
        place: &dyn Fn(&[u32]) -> Place,
        lost: &mut Vec<Skipped>,
    ) -> Value {
        match value {
            Value::Array(items) if indices.len() < depth => {
                let items = items.iter().zip(0..).map(|(item, index)| {
                    indices.push(index);
                    let changed = self.change_each(item, indices, depth, place, lost);
                    indices.pop();
                    changed
                });
                Value::Array(items.collect())
            }
            value if indices.len() == depth => {
                self.change_at(value, place(indices), SkipReason::NoSuchKeycode, lost)
            }
            value => self.change(value),
        }
    }

    /// The fields `fields` of the entries of a list.
    fn change_fields(
        &mut self,
        entries: &Value,
        fields: &[&str],
        place: fn(usize) -> Place,
        lost: &mut Vec<Skipped>,
    ) -> Value {
        let Value::Array(entries) = entries else { return entries.clone() };
        let entries = entries.iter().enumerate().map(|(index, entry)| {
            let Value::Object(entry) = entry else { return entry.clone() };
            let entry = entry.iter().map(|(field, value)| {
                let value = if fields.iter().any(|&f| *field == *f) {
                    self.change_at(value, place(index), SkipReason::NoSuchKeycode, lost)
                } else {
                    value.clone()
                };
                (field.clone(), value)
            });
            Value::Object(entry.collect::<Object>())
        });
        Value::Array(entries.collect())
    }
}

/// The parsed vial-gui file `data` with its hexadecimal keycodes as those of
/// the same keys in `vial_protocol`, and the places of keys that protocol
/// lacks. A name stands for the same key in every protocol; a number only in
/// that of the file.
pub(crate) fn with_hex_keycodes_of(data: &Object, vial_protocol: f64) -> (Object, Vec<Skipped>) {
    let mut lost = Vec::new();
    let from = js::number(data.get("vial_protocol"))
        .filter(|&p| js::is_integer(p) && (0.0..=6.0).contains(&p))
        .map(|p| p as i32);
    let to = vial_protocol as i32;
    let Some(from) = from.filter(|&p| js::is_integer(vial_protocol) && keycodes_differ(Some(p), to)) else {
        return (data.clone(), lost);
    };
    let mut hex = HexKeycodes { from, to, missing: false };
    let mut out = data.clone();
    let index = |at: &[u32], i: usize| at.get(i).copied().unwrap_or_default();
    let key = |at: &[u32]| Place::Key { layer: index(at, 0), row: index(at, 1), col: index(at, 2) };
    let encoder =
        |at: &[u32]| Place::Encoder { layer: index(at, 0), index: index(at, 1), direction: index(at, 2) };
    let tap_dance = |at: &[u32]| Place::TapDance { index: index(at, 0) as usize };
    let combo = |at: &[u32]| Place::Combo { index: index(at, 0) as usize };
    let nested: [(&str, usize, PlaceAt<'_>); 4] = [
        ("layout", 3, &key),
        ("encoder_layout", 3, &encoder),
        ("tap_dance", 1, &tap_dance),
        ("combo", 1, &combo),
    ];
    for (list, depth, place) in nested {
        if let Some(value) = data.get(list) {
            out.insert(list, hex.change_each(value, &mut Vec::new(), depth, place, &mut lost));
        }
    }
    let key_override = |index| Place::KeyOverride { index };
    let alt_repeat_key = |index| Place::AltRepeatKey { index };
    if let Some(value) = data.get("key_override") {
        let value = hex.change_fields(value, &["trigger", "replacement"], key_override, &mut lost);
        out.insert("key_override", value);
    }
    if let Some(value) = data.get("alt_repeat_key") {
        let value = hex.change_fields(value, &["keycode", "alt_keycode"], alt_repeat_key, &mut lost);
        out.insert("alt_repeat_key", value);
    }
    if let Some(Value::Array(macros)) = data.get("macro") {
        let macros = macros.iter().enumerate().map(|(index, actions)| {
            hex.missing = false;
            let changed = map_macro_keycodes(actions, &mut |value| hex.change(value));
            if hex.missing {
                lost.push(Skipped::new(Place::Macro { index }, SkipReason::Macro));
            }
            changed
        });
        out.insert("macro", Value::Array(macros.collect()));
    }
    (out, lost)
}

/// `actions` without the text characters a macro cannot type, and whether it
/// had any.
pub(crate) fn without_invalid_macro_text(actions: &Value) -> (Value, bool) {
    let Value::Array(items) = actions else { return (actions.clone(), false) };
    let mut found = false;
    let mut cleaned = Vec::with_capacity(items.len());
    for action in items {
        let text = js::array(Some(action))
            .filter(|parts| js::string(parts.first()).is_some_and(|tag| *tag == *"text"))
            .and_then(|parts| js::string(parts.get(1)))
            .filter(|text| !is_valid_macro_text(text));
        let Some(text) = text else {
            cleaned.push(action.clone());
            continue;
        };
        found = true;
        let kept: Vec<u16> =
            text.utf16_units().iter().copied().filter(|u| (0x20..=0x7e).contains(u)).collect();
        if !kept.is_empty() {
            let kept = Value::String(JsString::from_utf16(kept));
            cleaned.push(Value::Array(vec![js::text("text"), kept]));
        }
    }
    if found { (Value::Array(cleaned), true) } else { (actions.clone(), false) }
}
