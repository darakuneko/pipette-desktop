// SPDX-License-Identifier: GPL-2.0-or-later
//! Macros of a keyboard file, which holds them twice: as the numbers written
//! to the keyboard (`macros`) and by name (`macroJson`)
//! (`src/shared/vil-macros.ts`).

use pipette_js_json::Value;
use pipette_keycodes::KeycodeTable;

use crate::favorite_transfer::table_protocol;
use crate::js;
use crate::macros::{
    MacroAction, buffer_from_bytes, deserialize_macro, macro_actions_from_value, macro_actions_to_value,
    serialize_action, serialize_all_macros, split_macro_buffer,
};
use crate::vil_file::VilFile;

/// A part of a file that the conversion cannot read, where the TypeScript
/// throws.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum VilDataError {
    #[error("A macro of the file cannot be read")]
    Macro,
    #[error("An entry of the file cannot be read")]
    Entry,
    #[error("A keycode of the file cannot be read")]
    Keycode,
}

/// The numbers of `macros` with a 0 for KC_NO and with delays that overflow,
/// the form in which files with shifted macros hold them.
fn shifted_macro_bytes(macros: &[Vec<MacroAction>], vial_protocol: f64) -> Vec<f64> {
    let v2 = vial_protocol >= 2.0;
    let mut bytes = Vec::new();
    for actions in macros {
        for action in actions {
            match action {
                _ if v2 => bytes.extend(serialize_action(action, vial_protocol)),
                MacroAction::Text(_) => bytes.extend(serialize_action(action, vial_protocol)),
                MacroAction::Delay(_) => {}
                MacroAction::Tap(k) | MacroAction::Down(k) | MacroAction::Up(k) => {
                    let action = action.with_keycodes(k.iter().map(|&kc| kc & 0xff).collect());
                    bytes.extend(serialize_action(&action, vial_protocol));
                }
            }
        }
        bytes.push(0.0);
    }
    bytes
}

/// The number of a macro's keycode name. A keycode of a keyboard that is not
/// connected (M1, USER01, ...) reads as KC_NO in `deserialize`; the protocol
/// still knows it.
fn keycode_of(name: &Value, table: &KeycodeTable) -> i64 {
    match name {
        Value::Number(n) => *n as i64,
        Value::String(name) => table.try_deserialize(&name.to_string_lossy()).unwrap_or(0),
        // Anything else reads as KC_NO, unless its text is a name.
        other => table.resolve(&pipette_js_json::js_string(Some(other))).unwrap_or(0),
    }
}

/// Every macro as actions, or `None` when one of them is not macro JSON.
fn parse_macros(macro_json: &[Value], table: &KeycodeTable) -> Option<Vec<Vec<MacroAction>>> {
    macro_json.iter().map(|m| macro_actions_from_value(m, table)).collect()
}

/// `macro_json` with its keycode names as numbers in hex.
fn with_keycode_numbers(macro_json: &[Value], table: &KeycodeTable) -> Result<Vec<Value>, VilDataError> {
    macro_json
        .iter()
        .map(|actions| {
            let Value::Array(actions) = actions else { return Err(VilDataError::Macro) };
            let actions = actions
                .iter()
                .map(|action| match action {
                    Value::Array(parts)
                        if js::string(parts.first())
                            .is_some_and(|t| matches!(t.as_str(), Some("tap" | "down" | "up"))) =>
                    {
                        let mut out = vec![parts[0].clone()];
                        for name in &parts[1..] {
                            out.push(js::text(&format!("0x{}", hex(keycode_of(name, table)))));
                        }
                        Value::Array(out)
                    }
                    other => other.clone(),
                })
                .collect();
            Ok(Value::Array(actions))
        })
        .collect()
}

/// `n.toString(16)`.
fn hex(n: i64) -> String {
    let sign = if n < 0 { "-" } else { "" };
    format!("{sign}{:x}", n.unsigned_abs())
}

/// `count` macros of `macros` by name. `table` names the keycodes, and
/// `vial_protocol` says the format of the numbers.
pub fn macro_json_of(macros: &[f64], count: usize, vial_protocol: f64, table: &KeycodeTable) -> Vec<Value> {
    let split = split_macro_buffer(macros, count);
    (0..count)
        .map(|i| {
            let data = split.get(i).map(Vec::as_slice).unwrap_or_default();
            macro_actions_to_value(&deserialize_macro(data, vial_protocol), table)
        })
        .collect()
}

fn starts_with(bytes: &[f64], start: &[f64]) -> bool {
    start.len() <= bytes.len() && start.iter().zip(bytes).all(|(a, b)| a == b)
}

/// `vil` with macros that are what its keyboard holds: `macros` with the
/// right numbers, and a `macroJson` that says the same.
///
/// - Files exist whose `macros` hold a 0 inside a macro, for a KC_NO or for a
///   delay above the format's maximum. That ends the macro, so every macro
///   after it has the wrong number. Numbers that are exactly that form of
///   `macroJson` are rebuilt from it.
/// - `macroJson` can lack keys that the numbers have: a name that was unknown
///   when the file was saved is a KC_NO in it, and one that is unknown now
///   reads as KC_NO. It is made anew from the numbers then, which may go on
///   after the last macro, as a buffer read from a keyboard does.
///
/// `fallback_protocol` is for a file without its Vial protocol, and `table`
/// is the one of the keyboard on screen.
pub fn with_stored_macros(
    vil: &VilFile,
    fallback_protocol: f64,
    table: &KeycodeTable,
) -> Result<VilFile, VilDataError> {
    let macros = vil.macros();
    if macros.is_empty() || !js::truthy(vil.get("macroJson")) {
        return Ok(vil.clone());
    }
    let macro_json = vil.macro_json().ok_or(VilDataError::Macro)?;
    let said = vil.get("vialProtocol").filter(|v| **v != Value::Null);
    let protocol = said.map_or(fallback_protocol, |v| js::to_number(Some(v)));
    let numbering = match said {
        Some(Value::Number(n)) => *n,
        Some(_) => 0.0,
        None => fallback_protocol,
    };

    let reading = table.with_protocol(Some(table_protocol(numbering)));
    let read = parse_macros(macro_json, &reading);
    let named = parse_macros(&with_keycode_numbers(macro_json, &reading)?, &reading);
    if let Some(read) = &read
        && starts_with(&macros, &serialize_all_macros(read, protocol))
    {
        return Ok(vil.clone());
    }

    let in_place = named
        .filter(|named| {
            let shifted = shifted_macro_bytes(named, protocol);
            shifted.len() == macros.len() && starts_with(&macros, &shifted)
        })
        .map(|named| serialize_all_macros(&named, protocol));
    let mut out = vil.clone();
    let count = macro_json.len();
    let in_place = match in_place {
        Some(buffer) => {
            out.set("macros", numbers(&buffer));
            buffer
        }
        None => macros,
    };
    out.set("macroJson", Value::Array(macro_json_of(&in_place, count, protocol, table)));
    Ok(out)
}

pub(crate) fn numbers(values: &[f64]) -> Value {
    Value::Array(values.iter().map(|&n| js::num(n)).collect())
}

/// The `macros` property of a buffer read from a keyboard.
pub fn macros_value(bytes: &[u8]) -> Value {
    numbers(&buffer_from_bytes(bytes))
}
