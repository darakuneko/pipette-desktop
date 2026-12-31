// SPDX-License-Identifier: GPL-2.0-or-later
//! Macro JSON as typed by the user.

use gpui_kit::{App, SharedString};
use pipette_js_json::Value;
use pipette_keyboard_data::MacroAction;
use pipette_keyboard_data::macros::{macro_actions_from_value, macro_keycodes_fit};
use pipette_keycodes::KeycodeTable;

use crate::editors::keycode_names::is_valid_keycode;
use crate::i18n::{Args, Translate as _};

/// Why typed macro JSON is not taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// It is not macro JSON, or holds a keycode a macro cannot.
    Invalid,
    /// A name that names no keycode.
    UnknownKeycode(String),
}

impl Refusal {
    pub fn message(&self, cx: &App) -> SharedString {
        match self {
            Self::Invalid => cx.t("editor.macro.invalidJson"),
            Self::UnknownKeycode(name) => {
                cx.t_args("editor.tapDance.unknownKeycode", &Args::new().with("keycode", name.clone()))
            }
        }
    }
}

/// The first name among the keycodes of `value` that names none.
fn unknown_keycode(value: &Value, table: &KeycodeTable) -> Option<String> {
    let Value::Array(items) = value else { return None };
    items.iter().find_map(|item| {
        let Value::Array(parts) = item else { return None };
        let Some(Value::String(tag)) = parts.first() else { return None };
        if !matches!(tag.as_str(), Some("tap" | "down" | "up")) {
            return None;
        }
        parts.iter().skip(1).find_map(|part| match part {
            Value::String(name) => {
                let name = name.to_string_lossy();
                (!is_valid_keycode(&name, table)).then(|| name.into_owned())
            }
            _ => None,
        })
    })
}

/// The actions of one macro's parsed JSON.
pub fn actions_of(
    value: &Value,
    vial_protocol: i32,
    table: &KeycodeTable,
) -> Result<Vec<MacroAction>, Refusal> {
    if let Some(name) = unknown_keycode(value, table) {
        return Err(Refusal::UnknownKeycode(name));
    }
    macro_actions_from_value(value, table)
        .filter(|actions| macro_keycodes_fit(actions, vial_protocol))
        .ok_or(Refusal::Invalid)
}

/// The actions of one macro's JSON text.
pub fn parse_actions(
    text: &str,
    vial_protocol: i32,
    table: &KeycodeTable,
) -> Result<Vec<MacroAction>, Refusal> {
    let value = pipette_js_json::parse(text).map_err(|_| Refusal::Invalid)?;
    actions_of(&value, vial_protocol, table)
}
