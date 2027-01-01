// SPDX-License-Identifier: GPL-2.0-or-later
//! `set_macro`: replaces one macro, given in the form `get_macros` returns.
//! The macros are written as one buffer (as the macro editor saves), which has
//! to fit the keyboard's macro memory; the others keep their bytes. A macro
//! holding data that no action stands for takes only an empty list, which
//! clears it. Vial takes a macro buffer only while the keyboard is unlocked, so
//! the write always asks for the unlock.

use std::collections::HashSet;

use pipette_js_json::JsString;
use pipette_keyboard_data::MacroAction;
use pipette_keyboard_data::macros::{
    MAX_MACRO_DELAY_MS, buffer_to_bytes, held_macros, is_valid_macro_text, macro_actions_to_json,
    macro_shows_all, serialize_macros_over, split_macro_buffer,
};
use pipette_keycodes::is_macro_keycode_number;
use pipette_session::Keyboard;
use serde_json::{Value, json};

use super::{Act, Plan, Planned, summary};
use crate::Result;
use crate::args::{Args, integer, required_int};
use crate::keycodes::parse_keycode;
use crate::ports::{ApprovalRequest, Section, SectionTitle, ValueChange};

const MAX_MACRO_ACTIONS: usize = 256;
/// The Vial protocol whose macros take delays and 16-bit keycodes.
const ADVANCED_MACROS: i32 = 2;

fn parse_action(raw: &Value, keyboard: &Keyboard, at: &str) -> Result<MacroAction> {
    let shape = || {
        format!(
            "{at} must be [\"text\", \"...\"], [\"tap\"|\"down\"|\"up\", \"KC_...\", ...] or [\"delay\", ms]"
        )
    };
    let (kind, rest) = raw
        .as_array()
        .and_then(|a| a.split_first())
        .and_then(|(kind, rest)| Some((kind.as_str()?, rest)))
        .ok_or_else(shape)?;
    let protocol = keyboard.vial_protocol() as i32;
    let advanced = protocol >= ADVANCED_MACROS;
    let one = (rest.len() == 1).then(|| &rest[0]);
    match kind {
        "text" => {
            let text = one.and_then(Value::as_str).filter(|t| !t.is_empty()).map(JsString::from);
            text.filter(is_valid_macro_text)
                .map(MacroAction::Text)
                .ok_or_else(|| format!("{at}: text must be one non-empty string of printable ASCII"))
        }
        "tap" | "down" | "up" => {
            if rest.is_empty() {
                return Err(format!("{at}: {kind} needs at least one keycode"));
            }
            let keycodes = rest
                .iter()
                .enumerate()
                .map(|(i, id)| {
                    let what = format!("{at}[{}]", i + 1);
                    parse_keycode(Some(id), &keyboard.table, &what).map(i64::from)
                })
                .collect::<Result<Vec<i64>>>()?;
            // The serialization leaves KC_NO out, so the keyboard would not
            // hold the actions that the approval showed.
            if keycodes.contains(&0) {
                return Err(format!("{at}: KC_NO cannot be part of a macro"));
            }
            if !keycodes.iter().all(|&code| is_macro_keycode_number(code, protocol)) {
                let reason = if advanced {
                    "a macro cannot hold this keycode"
                } else {
                    "this keyboard's macros take only basic keycodes"
                };
                return Err(format!("{at}: {reason}"));
            }
            Ok(match kind {
                "tap" => MacroAction::Tap(keycodes),
                "down" => MacroAction::Down(keycodes),
                _ => MacroAction::Up(keycodes),
            })
        }
        "delay" => {
            if !advanced {
                return Err(format!("{at}: this keyboard's macros have no delays"));
            }
            one.filter(|v| v.is_number())
                .and_then(integer)
                .filter(|&ms| ms >= 0.0 && ms <= f64::from(MAX_MACRO_DELAY_MS))
                .map(MacroAction::Delay)
                .ok_or_else(|| format!("{at}: delay must be an integer from 0 to {MAX_MACRO_DELAY_MS} ms"))
        }
        other => Err(format!("{at}: {other} is not a macro action")),
    }
}

/// The keyboard's macros, one list of actions per slot.
fn current(keyboard: &Keyboard) -> Vec<Vec<MacroAction>> {
    let mut macros = keyboard.data.macros().unwrap_or_default();
    macros.resize(keyboard.data.macro_count, Vec::new());
    macros
}

fn buffer_text(keyboard: &Keyboard) -> String {
    json!(keyboard.data.macro_buffer).to_string()
}

pub(crate) fn set_macro(args: &Args, keyboard: &Keyboard) -> Result<Plan> {
    let count = keyboard.data.macro_count;
    if count == 0 {
        return Err("this keyboard has no macros".into());
    }
    let index = required_int(args, "index", i64::try_from(count).unwrap_or(i64::MAX))?;
    let index = usize::try_from(index).map_err(|_| "index is required".to_owned())?;
    let raw = args.get("actions").and_then(Value::as_array).filter(|a| a.len() <= MAX_MACRO_ACTIONS);
    let raw = raw.ok_or_else(|| format!("actions must be a list of at most {MAX_MACRO_ACTIONS} actions"))?;
    let next = raw
        .iter()
        .enumerate()
        .map(|(i, action)| parse_action(action, keyboard, &format!("actions[{i}]")))
        .collect::<Result<Vec<_>>>()?;
    let protocol = keyboard.data.vial_protocol;
    let stored = &keyboard.data.macro_buffer;
    let unshown =
        split_macro_buffer(stored, count).get(index).is_some_and(|held| !macro_shows_all(held, protocol));
    if unshown && !next.is_empty() {
        return Err(format!(
            "macro {index} holds data that cannot be shown and is kept as it is. Only Clear in the macro editor removes it, or set_macro with an empty list of actions."
        ));
    }
    let cleared: HashSet<usize> = next.is_empty().then_some(index).into_iter().collect();
    let mut updated = current(keyboard);
    let previous = std::mem::replace(&mut updated[index], next.clone());
    // Every macro with the 0 that ends it.
    let written = serialize_macros_over(stored, &updated, protocol, &cleared);
    let buffer = buffer_to_bytes(&written);
    let size = keyboard.data.macro_buffer_size;
    if buffer.len() > size {
        return Err(format!("the macros would take {} bytes; this keyboard has {size}", buffer.len()));
    }
    let shown = macro_actions_to_json(&previous, &keyboard.table);
    let after = macro_actions_to_json(&next, &keyboard.table);
    let (before, seen) = Planned(keyboard).before(buffer_text);
    let actions: Value = serde_json::from_str(&after).map_err(|e| e.to_string())?;
    let changed = shown != after || unshown;
    let change = ValueChange { label: index.to_string(), before: shown, after };
    let parsed = held_macros(&written, &updated, protocol);
    Ok(Plan {
        has_changes: changed,
        request: ApprovalRequest {
            tool: "set_macro",
            keys: None,
            sections: Some(vec![Section { title: SectionTitle::Macros, changes: vec![change] }]),
            backup: true,
            caution: None,
        },
        before,
        seen,
        unlock: true,
        summary: summary(json!({ "index": index, "actions": actions })),
        act: Act::Macros { buffer, parsed },
    })
}
