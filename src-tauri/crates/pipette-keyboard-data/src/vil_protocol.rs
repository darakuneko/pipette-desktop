// SPDX-License-Identifier: GPL-2.0-or-later
//! A keyboard file for a keyboard of another Vial protocol
//! (`src/shared/vil-protocol.ts`). The file holds keycodes as numbers, which
//! are not the same in every protocol.

use std::collections::HashSet;

use pipette_js_json::{Object, Value};
use pipette_keycodes::{
    KeycodeTable, convert_keycode, is_known_vial_protocol, is_macro_keycode_number, keycodes_differ,
};

use crate::apply::{Place, SkipReason, Skipped, entry_place, position};
use crate::favorite_types::{ENTRY_TYPES, keycode_fields};
use crate::js;
use crate::macros::{
    MacroAction, deserialize_all_macros, is_valid_macro_text, macro_reads_as, serialize_macros_over,
    split_macro_buffer,
};
use crate::vil_file::VilFile;
use crate::vil_macros::{VilDataError, macro_json_of, numbers, with_stored_macros};

/// The Vial protocol of `vil` when it is one a keyboard reports.
pub fn known_protocol(vil: &VilFile) -> Option<i32> {
    let protocol = vil.vial_protocol().filter(|&p| js::is_integer(p) && (0.0..=6.0).contains(&p))?;
    let protocol = protocol as i32;
    is_known_vial_protocol(Some(protocol)).then_some(protocol)
}

/// The keycodes of the protocol of `vil`, for an export that names them.
/// Unlike [`vil_for_keyboard`], this loses no key that another protocol
/// lacks.
pub fn table_for_file(vil: &VilFile, table: &KeycodeTable) -> KeycodeTable {
    table.with_protocol(known_protocol(vil))
}

/// The number of `code` of protocol `from` in protocol `to`, or `None` when
/// `to` lacks the key.
pub(crate) fn converted(code: i64, from: i32, to: i32) -> Option<i64> {
    let new = convert_keycode(code, from, to);
    (new != 0 || code == 0).then_some(new)
}

/// Whether a `to` macro holds everything `actions` of a `from` one do, and the
/// actions with its keycodes.
fn convert_macro(actions: &[MacroAction], from: i32, to: i32) -> Option<Vec<MacroAction>> {
    actions
        .iter()
        .map(|action| match action {
            MacroAction::Text(_) => Some(action.clone()),
            MacroAction::Delay(_) => (to >= 2).then(|| action.clone()),
            MacroAction::Tap(keycodes) | MacroAction::Down(keycodes) | MacroAction::Up(keycodes) => {
                let keycodes = keycodes
                    .iter()
                    .map(|&code| {
                        converted(code, from, to)
                            .filter(|&new| new <= 0xffff && is_macro_keycode_number(new, to))
                    })
                    .collect::<Option<Vec<_>>>()?;
                Some(action.with_keycodes(keycodes))
            }
        })
        .collect()
}

/// `vil` as a keyboard of `vial_protocol` holds it: its macros put right
/// ([`with_stored_macros`]), its keycodes those of the same keys, and its
/// macros in the keyboard's format. A file that does not say its protocol is
/// taken to be of the keyboard's. `table` is the one of the keyboard on
/// screen.
///
/// What the keyboard's protocol cannot hold is reported: a keycode it lacks
/// reads as KC_NO in the file returned, and a macro that would lose anything
/// is empty.
pub fn vil_for_keyboard(
    vil: &VilFile,
    vial_protocol: f64,
    table: &KeycodeTable,
) -> Result<(VilFile, Vec<Skipped>), VilDataError> {
    let stored = with_stored_macros(vil, vial_protocol, table)?;
    let mut lost = Vec::new();
    let Some(from) = known_protocol(&stored) else { return Ok((stored, lost)) };
    if !js::is_integer(vial_protocol) || !(0.0..=6.0).contains(&vial_protocol) {
        return Ok((stored, lost));
    }
    let to = vial_protocol as i32;
    let numbers_differ = keycodes_differ(Some(from), to);
    // Protocols below 2 have their own macro format.
    let formats_differ = (from < 2) != (to < 2);
    if !numbers_differ && !formats_differ {
        return Ok((stored, lost));
    }

    let mut out = stored.clone();
    out.set("vialProtocol", js::num(vial_protocol));
    if numbers_differ {
        convert_keycodes(&stored, from, to, &mut out, &mut lost)?;
    }

    let macros = stored.macros();
    if !macros.is_empty() {
        let count = stored.macro_json().map(Vec::len);
        let parsed = deserialize_all_macros(&macros, f64::from(from), count.unwrap_or(usize::MAX));
        // Lost macros are written empty, whatever their bytes read as. So is
        // one that has to be written anew and has text that cannot be typed.
        let old = split_macro_buffer(&macros, parsed.len());
        let typed = |actions: &[MacroAction]| {
            actions.iter().all(|a| !matches!(a, MacroAction::Text(text) if !is_valid_macro_text(text)))
        };
        let mut emptied = HashSet::new();
        let parsed: Vec<Vec<MacroAction>> = parsed
            .iter()
            .enumerate()
            .map(|(index, actions)| {
                let kept = |converted: &Vec<MacroAction>| {
                    typed(converted)
                        || old.get(index).is_some_and(|b| macro_reads_as(b, converted, vial_protocol))
                };
                convert_macro(actions, from, to).filter(kept).unwrap_or_else(|| {
                    lost.push(Skipped::new(Place::Macro { index }, SkipReason::Macro));
                    emptied.insert(index);
                    Vec::new()
                })
            })
            .collect();
        let mut buffer = serialize_macros_over(&macros, &parsed, vial_protocol, &emptied);
        // The zeros end the macros that only the keyboard has: keep the
        // length.
        if buffer.len() < macros.len() {
            buffer.resize(macros.len(), 0.0);
        }
        out.set("macros", numbers(&buffer));
        if let Some(count) = count {
            let named = macro_json_of(&buffer, count, vial_protocol, table);
            out.set("macroJson", Value::Array(named));
        }
    }
    Ok((out, lost))
}

/// The keymap, encoders and entries of `stored` in protocol `to`, into `out`.
fn convert_keycodes(
    stored: &VilFile,
    from: i32,
    to: i32,
    out: &mut VilFile,
    lost: &mut Vec<Skipped>,
) -> Result<(), VilDataError> {
    // The number, and whether `to` lacks the key. What is not a whole number
    // stays, for the writes to leave out.
    let convert = |value: &Value| match js::number(Some(value)) {
        Some(n) if js::is_integer(n) => match converted(n as i64, from, to) {
            Some(new) => (js::num(new as f64), false),
            None => (js::num(0.0), true),
        },
        _ => (value.clone(), false),
    };
    let mut record = |property: &str, place: fn([u32; 3]) -> Place| {
        let entries = js::entries(stored.get(property)).ok_or(VilDataError::Keycode)?;
        let mut object = Object::new();
        for (key, value) in entries {
            let (new, missing) = convert(&value);
            if missing && let Some(position) = position(&key) {
                lost.push(Skipped::new(place(position), SkipReason::NoSuchKeycode));
            }
            object.insert(key, new);
        }
        out.set(property, Value::Object(object));
        Ok::<(), VilDataError>(())
    };
    record("keymap", |[layer, row, col]| Place::Key { layer, row, col })?;
    record("encoderLayout", |[layer, index, direction]| Place::Encoder { layer, index, direction })?;
    for ty in ENTRY_TYPES {
        let fields = keycode_fields(ty);
        let entries = js::array(stored.get(ty.name())).ok_or(VilDataError::Entry)?;
        let entries = entries
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                let mut missing = false;
                let entry = js::entries(Some(entry))
                    .ok_or(VilDataError::Entry)?
                    .into_iter()
                    .map(|(field, value)| {
                        if !fields.iter().any(|&f| field == *f) {
                            return (field, value);
                        }
                        let (new, lacks) = convert(&value);
                        missing |= lacks;
                        (field, new)
                    })
                    .collect::<Object>();
                if missing {
                    lost.push(Skipped::new(entry_place(ty, index), SkipReason::NoSuchKeycode));
                }
                Ok(Value::Object(entry))
            })
            .collect::<Result<Vec<_>, VilDataError>>()?;
        out.set(ty.name(), Value::Array(entries));
    }
    Ok(())
}
