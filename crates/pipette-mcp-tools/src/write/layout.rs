// SPDX-License-Identifier: GPL-2.0-or-later
//! `set_encoder` (the keycode an encoder sends on a layer) and
//! `set_layout_options` (one layout option's value). A layout option decides
//! which physical keys exist, so its approval also lists the keys that appear
//! or go away, with their layer 0 keycode on the side where they exist.

use std::collections::BTreeSet;

use pipette_layout::{
    LayoutOption, LayoutOptionValues, pack_layout_options, parse_layout_labels, unpack_layout_options,
};
use pipette_session::{EncoderWrite, Keyboard, Slot};
use serde_json::{Value, json};

use super::{Act, Plan, Planned, summary};
use crate::Result;
use crate::args::{Args, integer, required_int};
use crate::device::{layout_labels, visible_keys};
use crate::json::num;
use crate::keycodes::{parse_keycode, qmk_id};
use crate::ports::{ApprovalRequest, Section, SectionTitle, ValueChange};

pub(crate) fn set_encoder(args: &Args, keyboard: &Keyboard) -> Result<Plan> {
    let count = keyboard.data.encoder_count;
    if count == 0 {
        return Err("this keyboard has no encoders".into());
    }
    let layer = required_int(args, "layer", i64::from(keyboard.layers()))?;
    let index = required_int(args, "index", i64::from(count))?;
    let name = args.get("direction").and_then(Value::as_str);
    let (name, direction) = match name {
        Some("cw") => ("cw", 0),
        Some("ccw") => ("ccw", 1),
        _ => return Err("direction must be cw or ccw".into()),
    };
    let keycode = parse_keycode(args.get("keycode"), &keyboard.table, "keycode")?;
    let layer = u8::try_from(layer).map_err(|_| "layer is required".to_owned())?;
    let index = u8::try_from(index).map_err(|_| "index is required".to_owned())?;
    let slot = Slot::Encoder { index, direction };
    let current = keyboard.keycode_of(layer, slot).unwrap_or(0);
    let (before, seen) = Planned(keyboard)
        .before(move |k| k.keycode_of(layer, slot).map_or_else(|| "null".into(), |c| c.to_string()));
    let change = ValueChange {
        label: format!("{layer},{index},{name}"),
        before: qmk_id(&keyboard.table, current),
        after: qmk_id(&keyboard.table, keycode),
    };
    Ok(Plan {
        has_changes: current != i64::from(keycode),
        request: ApprovalRequest {
            tool: "set_encoder",
            keys: None,
            sections: Some(vec![Section { title: SectionTitle::Encoders, changes: vec![change] }]),
            backup: true,
            caution: None,
        },
        before,
        seen,
        unlock: keyboard.table.is_reset_keycode(keycode),
        summary: summary(json!({
            "layer": layer, "index": index, "direction": name,
            "keycode": qmk_id(&keyboard.table, keycode),
        })),
        act: Act::Encoder(EncoderWrite { layer, index, direction, keycode }),
    })
}

/// The option's name; a definition may give an option no label at all.
fn option_name(option: &LayoutOption) -> String {
    option.labels.first().cloned().unwrap_or_else(|| format!("option {}", option.index))
}

fn find_option<'a>(raw: Option<&Value>, options: &'a [LayoutOption]) -> Result<&'a LayoutOption> {
    let found = match raw {
        Some(n @ Value::Number(_)) => {
            n.as_f64().and_then(|n| options.iter().find(|o| f64::from(o.index) == n))
        }
        Some(Value::String(name)) => {
            let wanted = name.trim().to_lowercase();
            options.iter().find(|o| option_name(o).to_lowercase() == wanted)
        }
        _ => None,
    };
    found.ok_or_else(|| {
        "option must be the index or the name of one of the layout options (see get_layout_options)".into()
    })
}

/// The value `raw` asks for: true / false for an on/off option, a choice's
/// index for the others.
fn option_value(raw: Option<&Value>, option: &LayoutOption) -> Result<u32> {
    let name = option_name(option);
    if option.labels.len() <= 1 {
        return match raw {
            Some(Value::Bool(b)) => Ok(u32::from(*b)),
            _ => Err(format!("{name} takes true or false")),
        };
    }
    let choices = option.labels.len() - 1;
    let value = raw.filter(|v| v.is_number()).and_then(integer);
    value
        .filter(|&n| n >= 0.0 && n < choices as f64)
        .map(|n| n as u32)
        .ok_or_else(|| format!("{name} takes a choice index from 0 to {}", choices - 1))
}

fn option_text(option: &LayoutOption, value: u32) -> String {
    if option.labels.len() <= 1 {
        return (value == 1).to_string();
    }
    option.labels.get(value as usize + 1).cloned().unwrap_or_else(|| value.to_string())
}

/// The keys shown under only one of `before` and `after`, by row and col.
fn key_changes(
    keyboard: &Keyboard,
    before: &LayoutOptionValues,
    after: &LayoutOptionValues,
) -> Vec<(u32, u32, ValueChange)> {
    let shown = |values: &LayoutOptionValues| -> BTreeSet<(u32, u32)> {
        visible_keys(keyboard, values).into_iter().map(|(_, row, col)| (row, col)).collect()
    };
    let (then, now) = (shown(before), shown(after));
    then.symmetric_difference(&now)
        .map(|&(row, col)| {
            let id = qmk_id(&keyboard.table, layer0(keyboard, row, col).unwrap_or(0));
            let change = ValueChange {
                label: format!("{row},{col}"),
                before: if then.contains(&(row, col)) { id.clone() } else { String::new() },
                after: if now.contains(&(row, col)) { id } else { String::new() },
            };
            (row, col, change)
        })
        .collect()
}

fn layer0(keyboard: &Keyboard, row: u32, col: u32) -> Option<i64> {
    keyboard.keycode(0, u8::try_from(row).ok()?, u8::try_from(col).ok()?)
}

pub(crate) fn set_layout_options(args: &Args, keyboard: &Keyboard) -> Result<Plan> {
    let labels = layout_labels(keyboard);
    let options = parse_layout_labels(Some(&labels));
    if options.is_empty() {
        return Err("this keyboard has no layout options".into());
    }
    let held = keyboard.data.layout_options;
    if held < 0.0 {
        return Err("the layout options have not been read from the keyboard yet".into());
    }
    let option = find_option(args.get("option"), &options)?;
    let value = option_value(args.get("value"), option)?;
    let current = unpack_layout_options(held as i64, &options);
    let mut next = current.clone();
    next.insert(option.index, value);
    // `pack_layout_options` gives a signed 32-bit number; its bits are written.
    let packed = pack_layout_options(&next, &options) as u32;
    let previous = current.get(&option.index).copied().unwrap_or(0);
    let keys = key_changes(keyboard, &current, &next);
    let places: Vec<(u32, u32)> = keys.iter().map(|&(row, col, _)| (row, col)).collect();
    // The request shows the listed keys' layer 0 keycodes, so they are
    // compared with the options; which keys are listed follows from the
    // options.
    let (before, seen) = Planned(keyboard).before(move |k| {
        let codes: Vec<Option<i64>> = places.iter().map(|&(row, col)| layer0(k, row, col)).collect();
        json!([num(k.data.layout_options), codes]).to_string()
    });
    let name = option_name(option);
    let text = option_text(option, value);
    let change =
        ValueChange { label: name.clone(), before: option_text(option, previous), after: text.clone() };
    let mut sections = vec![Section { title: SectionTitle::LayoutOptions, changes: vec![change] }];
    if !keys.is_empty() {
        let changes = keys.into_iter().map(|(_, _, change)| change).collect();
        sections.push(Section { title: SectionTitle::LayoutKeys, changes });
    }
    Ok(Plan {
        has_changes: f64::from(packed) != held,
        request: ApprovalRequest {
            tool: "set_layout_options",
            keys: None,
            sections: Some(sections),
            backup: true,
            caution: None,
        },
        before,
        seen,
        unlock: false,
        summary: summary(json!({ "option": name, "value": text, "layoutOptions": packed })),
        act: Act::LayoutOptions(packed),
    })
}
