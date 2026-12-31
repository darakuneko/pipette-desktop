// SPDX-License-Identifier: GPL-2.0-or-later
//! Reading a file to apply to a keyboard (the parsing part of
//! `useFileIO.ts`), with what of it cannot be taken over.

use pipette_js_json::{Object, ParseError, Value};
use pipette_keycodes::{KeycodeTable, is_known_vial_protocol, is_macro_keycode_number};

use crate::apply::{LayoutFile, Place, SkipReason, Skipped, macros_with_dropped_text};
use crate::js;
use crate::macros::{MacroAction, buffer_from_bytes, macro_actions_from_value, serialize_macro};
use crate::vial_gui_dialect::{with_hex_keycodes_of, without_invalid_macro_text};
use crate::vil_compat::{is_vial_gui_file, setting_width, vial_gui_to_vil};
use crate::vil_file::{VilFile, is_vil_file};
use crate::vil_macros::VilDataError;

#[derive(Debug, thiserror::Error)]
pub enum LayoutFileError {
    #[error(transparent)]
    Json(#[from] ParseError),
    /// Neither a Pipette nor a vial-gui file.
    #[error("Not a keyboard file")]
    Unknown,
    #[error("The file has a value that is not a keycode")]
    Keycode,
    #[error(transparent)]
    Data(#[from] VilDataError),
}

/// Whether `value` is a keycode name that would read as KC_NO without being
/// one of its names.
fn is_unknown_name(value: &Value, table: &KeycodeTable) -> bool {
    let Value::String(name) = value else { return false };
    let name = name.to_string_lossy();
    table.deserialize(&name) == 0 && table.try_deserialize(&name) != Some(0)
}

/// The actions of one macro of a vial-gui file, or `None` when the macro of a
/// `vial_protocol` keyboard would not hold all of it.
fn whole_macro(value: &Value, vial_protocol: f64, table: &KeycodeTable) -> Option<Vec<MacroAction>> {
    let unknown = js::array(Some(value))?.iter().any(|action| {
        js::array(Some(action)).is_some_and(|parts| parts.iter().skip(1).any(|p| is_unknown_name(p, table)))
            && js::string(js::element(Some(action), 0).as_ref()).is_some_and(|tag| *tag != *"text")
    });
    if unknown {
        return None;
    }
    let actions = macro_actions_from_value(value, table)?;
    // Only a number below 2 means the format with one-byte keycodes and no
    // delays.
    let format = if vial_protocol < 2.0 { 0 } else { 6 };
    let held = actions.iter().all(|action| match action {
        MacroAction::Delay(_) => format != 0,
        action => action.keycodes().is_none_or(|keycodes| {
            keycodes.iter().all(|&code| code <= 0xffff && is_macro_keycode_number(code, format))
        }),
    });
    held.then_some(actions)
}

/// The places of a vial-gui file whose names are unknown, and its settings
/// that are not values.
fn vial_gui_losses(data: &Object, table: &KeycodeTable) -> Vec<Skipped> {
    let mut lost = Vec::new();
    let mut check = |value: Option<Value>, place: Place| {
        if value.is_some_and(|v| is_unknown_name(&v, table)) {
            lost.push(Skipped::new(place, SkipReason::NoSuchKeycode));
        }
    };
    let items = |value: Option<&Value>| {
        let length = js::length(value).unwrap_or(0);
        (0..length).map(|i| js::element(value, i)).collect::<Vec<_>>()
    };
    let index = |i: usize| u32::try_from(i).unwrap_or(u32::MAX);
    for (l, layer) in items(data.get("layout")).iter().enumerate() {
        for (r, row) in items(layer.as_ref()).iter().enumerate() {
            for (c, value) in items(row.as_ref()).into_iter().enumerate() {
                check(value, Place::Key { layer: index(l), row: index(r), col: index(c) });
            }
        }
    }
    for (l, layer) in items(data.get("encoder_layout")).iter().enumerate() {
        for (e, pair) in items(layer.as_ref()).iter().enumerate() {
            for (d, value) in items(pair.as_ref()).into_iter().take(2).enumerate() {
                let place = Place::Encoder { layer: index(l), index: index(e), direction: index(d) };
                check(value, place);
            }
        }
    }
    for (i, entry) in items(data.get("tap_dance")).iter().enumerate() {
        for field in 0..4 {
            check(js::element(entry.as_ref(), field), Place::TapDance { index: i });
        }
    }
    for (i, entry) in items(data.get("combo")).iter().enumerate() {
        for field in 0..5 {
            check(js::element(entry.as_ref(), field), Place::Combo { index: i });
        }
    }
    let named = [
        ("key_override", ["trigger", "replacement"], (|index| Place::KeyOverride { index }) as fn(_) -> _),
        ("alt_repeat_key", ["keycode", "alt_keycode"], |index| Place::AltRepeatKey { index }),
    ];
    for (list, fields, place) in named {
        for (i, entry) in items(data.get(list)).iter().enumerate() {
            for field in fields {
                check(js::property(entry.as_ref(), field).cloned(), place(i));
            }
        }
    }
    for (key, value) in js::entries(data.get("settings")).unwrap_or_default() {
        let key = key.to_string_lossy();
        let qsid = js::string_to_number(&key);
        if js::is_integer(qsid) && (0.0..=65535.0).contains(&qsid) && !fits_setting(&key, &value) {
            let place = Place::QmkSetting { qsid: qsid as u16 };
            lost.push(Skipped::new(place, SkipReason::InvalidValue));
        }
    }
    lost
}

/// Whether the setting `qsid` holds `value` as a vial-gui file writes it. A
/// 4-byte value with its top bit set can be written as the negative number of
/// the same bits.
fn fits_setting(qsid: &str, value: &Value) -> bool {
    let width = setting_width(qsid).min(4) as u32;
    let low = if width == 4 { f64::from(i32::MIN) } else { 0.0 };
    let above = f64::from(2_u32).powi(8 * width as i32);
    js::number(Some(value)).is_some_and(|n| js::is_integer(n) && n >= low && n < above)
}

/// The keyboard file in the text of a `.vil` or `.pipette` file, ready to be
/// applied. `keyboard_protocol` and `table` are those of the keyboard on
/// screen: the keycode names of a vial-gui file are read as its keycodes.
pub fn read_layout_file(
    raw: &str,
    keyboard_protocol: Option<i32>,
    table: &KeycodeTable,
) -> Result<LayoutFile, LayoutFileError> {
    let parsed = pipette_js_json::parse(raw)?;
    let source = if is_vil_file(&parsed) {
        let file = VilFile::from_value(parsed).map_err(|_| LayoutFileError::Unknown)?;
        let text_left_out = macros_with_dropped_text(&file, table);
        LayoutFile { text_left_out, ..LayoutFile::from(file) }
    } else {
        let data = match &parsed {
            Value::Object(data) if is_vial_gui_file(&parsed) => data,
            _ => return Err(LayoutFileError::Unknown),
        };
        let said = data.get("vial_protocol").filter(|v| **v != Value::Null).cloned();
        let protocol = keyboard_protocol
            .filter(|p| is_known_vial_protocol(Some(*p)))
            .map(|p| js::num(f64::from(p)))
            .or(said)
            .unwrap_or_else(|| js::num(6.0));
        let number = js::to_number(Some(&protocol));
        let (data, mut lost) = with_hex_keycodes_of(data, number);
        lost.extend(vial_gui_losses(&data, table));

        let macros = match data.get("macro") {
            None | Some(Value::Null) => &[][..],
            Some(Value::Array(macros)) => macros,
            Some(_) => return Err(VilDataError::Macro.into()),
        };
        let mut named = Vec::with_capacity(macros.len());
        let mut text_left_out = Vec::new();
        let mut buffer = Vec::new();
        for (index, actions) in macros.iter().enumerate() {
            let (actions, changed) = without_invalid_macro_text(actions);
            let place = Place::Macro { index };
            let held = lost.iter().all(|l| l.place != place);
            // The bytes of a macro that is reported stand in the file all the
            // same; the report keeps them from being written.
            match whole_macro(&actions, number, table) {
                Some(parsed) => {
                    buffer.extend(serialize_macro(&parsed, number));
                    if changed && held {
                        text_left_out.push(index);
                    }
                }
                None if held => lost.push(Skipped::new(place, SkipReason::Macro)),
                None => {}
            }
            buffer.extend(buffer_from_bytes(&[0]));
            named.push(actions);
        }
        let mut file = vial_gui_to_vil(&data, raw, &buffer, table)?;
        file.set("macroJson", Value::Array(named));
        file.set("vialProtocol", protocol);
        let unmentioned = match data.get("layout_options") {
            None | Some(Value::Null) => vec![Place::LayoutOptions],
            Some(_) => Vec::new(),
        };
        LayoutFile { file, lost, unmentioned, text_left_out }
    };
    if !source.file.has_valid_keycodes() {
        return Err(LayoutFileError::Keycode);
    }
    Ok(source)
}
