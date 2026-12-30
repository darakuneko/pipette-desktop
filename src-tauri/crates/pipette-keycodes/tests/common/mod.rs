// SPDX-License-Identifier: GPL-2.0-or-later
//! Reading the fixtures that `scripts/port-goldens/pipette-keycodes.ts` records.

#![allow(dead_code, clippy::unwrap_used)]

use std::collections::HashSet;

use pipette_keycodes::{CustomKeycode, KeyboardContext, Keycode, KeycodeTable, TooltipValue};
use serde_json::{Map, Value, json};

pub fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

pub fn array(value: &Value) -> &[Value] {
    value.as_array().unwrap_or_else(|| panic!("not an array: {value}"))
}

pub fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_else(|| panic!("not a string: {value}"))
}

/// A recorded number. Beyond 2^53 the fixture holds the shortest text of the
/// double, so it is read as one.
pub fn int(value: &Value) -> i64 {
    value.as_f64().unwrap_or_else(|| panic!("not a number: {value}")) as i64
}

pub fn strings(value: &Value) -> Vec<String> {
    array(value).iter().map(|v| text(v).to_string()).collect()
}

/// A keycode in the shape the fixtures record one.
pub fn keycode_json(kc: &Keycode) -> Value {
    let params = (!kc.tooltip_params.is_empty()).then(|| {
        kc.tooltip_params
            .iter()
            .map(|(name, value)| {
                let value = match value {
                    TooltipValue::Int(n) => json!(n),
                    TooltipValue::Text(t) => json!(t),
                };
                (name.to_string(), value)
            })
            .collect::<Map<_, _>>()
    });
    json!({
        "qmkId": kc.qmk_id,
        "cExportId": kc.c_export_id,
        "label": kc.label,
        "tooltip": kc.tooltip,
        "tooltipKey": kc.tooltip_key,
        "tooltipParams": params,
        "masked": kc.masked,
        "printable": kc.printable,
        "alias": kc.alias,
        "requiresFeature": kc.requires_feature,
        "hidden": kc.hidden,
    })
}

pub fn keyboard(spec: &Value) -> KeyboardContext {
    let count = |name: &str| u32::try_from(int(&spec[name])).unwrap();
    let optional = |value: &Value| value.as_str().map(str::to_string);
    KeyboardContext {
        vial_protocol: int(&spec["vialProtocol"]) as i32,
        layers: count("layers"),
        macro_count: count("macroCount"),
        tap_dance_count: count("tapDanceCount"),
        custom_keycodes: spec["customKeycodes"].as_array().map(|list| {
            list.iter()
                .map(|c| CustomKeycode {
                    name: optional(&c["name"]),
                    title: optional(&c["title"]),
                    short_name: optional(&c["shortName"]),
                })
                .collect()
        }),
        midi: text(&spec["midi"]).to_string(),
        supported_features: strings(&spec["supportedFeatures"]).into_iter().collect::<HashSet<_>>(),
    }
}

/// The table of a recorded context.
pub fn table(protocol: &Value, spec: &Value) -> KeycodeTable {
    if spec.is_null() {
        KeycodeTable::new(int(protocol) as i32)
    } else {
        KeycodeTable::for_keyboard(&keyboard(spec)).unwrap()
    }
}

/// FNV-1a over the lines, each followed by a newline.
pub fn hash(lines: impl Iterator<Item = String>) -> u32 {
    let mut hash = 0x811c_9dc5_u32;
    for line in lines {
        for byte in line.bytes().chain(std::iter::once(b'\n')) {
            hash = (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193);
        }
    }
    hash
}

/// Checks `line` for every 16-bit number against the recorded hash of each
/// block of 256.
pub fn assert_blocks(recorded: &Value, context: &str, line: impl Fn(i64) -> String) {
    let blocks = array(recorded);
    assert_eq!(blocks.len(), 256);
    for (high, expected) in blocks.iter().enumerate() {
        let start = (high as i64) << 8;
        let actual = hash((start..start + 256).map(&line));
        assert_eq!(
            i64::from(actual),
            int(expected),
            "{context}: the block at 0x{start:04x} differs; first line {}",
            line(start)
        );
    }
}
