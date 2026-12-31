// SPDX-License-Identifier: GPL-2.0-or-later
//! The reads of the connected keyboard: its status, keymap, dynamic entries,
//! macros, QMK settings, lighting, encoders and layout options, as the app
//! holds them (nothing is read from the device again). Keycodes come out as
//! QMK ids under the keyboard's protocol.

use pipette_keyboard_data::entries::{
    raw_alt_repeat_key_entry, raw_combo_entry, raw_key_override_entry, raw_tap_dance_entry,
};
use pipette_keyboard_data::lighting_effects::{RGBLIGHT, VIALRGB};
use pipette_keyboard_data::macros::macro_actions_to_value;
use pipette_keyboard_data::qmk_settings::{QMK_SETTINGS_TABS, QmkFieldKind};
use pipette_layout::{
    KeyboardDefinition, KleKey, LayoutLabel, LayoutOptionValues, decode_layout_options, filter_visible_keys,
    reposition_layout_keys,
};
use pipette_session::{Keyboard, Slot};
use serde_json::{Map, Value, json};

use crate::Result;
use crate::args::{as_args, optional_int};
use crate::json::{from_js, num, round};
use crate::keycodes::{alt_repeat_key_view, combo_view, key_override_view, qmk_id, tap_dance_view};

pub(crate) fn definition(keyboard: &Keyboard) -> Option<KeyboardDefinition> {
    keyboard.data.definition.clone().map(KeyboardDefinition::from_value)
}

pub(crate) fn layout_labels(keyboard: &Keyboard) -> Vec<LayoutLabel> {
    definition(keyboard).and_then(|d| d.layout_labels().map(<[_]>::to_vec)).unwrap_or_default()
}

/// The keys the keymap editor draws under the layout options `options`: each
/// chosen option moved to its block's place, the others and decals left out.
/// Encoders have no keymap position.
pub(crate) fn visible_keys(keyboard: &Keyboard, options: &LayoutOptionValues) -> Vec<(KleKey, u32, u32)> {
    let keys = reposition_layout_keys(&keyboard.layout.keys, options);
    filter_visible_keys(&keys, options)
        .into_iter()
        .filter_map(|key| key.matrix_pos().map(|pos| (key.clone(), pos.row, pos.col)))
        .collect()
}

pub(crate) fn status(shown: Option<(&Keyboard, &str)>) -> Value {
    let Some((keyboard, device_name)) = shown else { return json!({ "shown": false }) };
    let name = definition(keyboard).and_then(|d| d.name().map(str::to_owned));
    let data = &keyboard.data;
    json!({
        "shown": true,
        "name": name.unwrap_or_else(|| device_name.to_owned()),
        "deviceName": device_name,
        "uid": keyboard.uid(),
        "vialProtocol": num(data.vial_protocol),
        "viaProtocol": num(data.via_protocol),
        "layers": data.layers,
        "matrix": { "rows": num(data.rows), "cols": num(data.cols) },
        // `null` while the device has not answered the lock query.
        "locked": data.unlocked.map(|unlocked| !unlocked),
    })
}

/// Whether the keyboard has a keymap to show or compare.
pub(crate) fn has_keymap(keyboard: &Keyboard) -> bool {
    keyboard.layers() > 0 && keyboard.rows() > 0 && keyboard.cols() > 0
}

/// The QMK id at a place of the keymap; `KC_NO` where nothing was read.
pub(crate) fn id_at(keyboard: &Keyboard, layer: u32, row: u32, col: u32) -> String {
    let code = match (u8::try_from(layer), u8::try_from(row), u8::try_from(col)) {
        (Ok(layer), Ok(row), Ok(col)) => keyboard.keycode(layer, row, col),
        _ => None,
    };
    qmk_id(&keyboard.table, code.unwrap_or(0))
}

pub(crate) fn keymap(args: &Value, keyboard: &Keyboard) -> Result<Value> {
    let only = optional_int(&as_args(args)?, "layer", 0, 31)?.and_then(|l| u32::try_from(l).ok());
    if !has_keymap(keyboard) {
        return Err("The keyboard has no keymap loaded yet.".into());
    }
    let layers = keyboard.layers();
    if only.is_some_and(|layer| layer >= layers) {
        return Err(format!("layer must be below {layers}"));
    }
    let labels = layout_labels(keyboard);
    let options = decode_layout_options(keyboard.data.layout_options as i64, &labels);
    let keys = visible_keys(keyboard, &options);
    let (rows, cols) = (keyboard.rows(), keyboard.cols());
    let layer_indexes = only.map_or_else(|| (0..layers).collect(), |layer| vec![layer]);
    Ok(json!({
        "uid": keyboard.uid(),
        "layerCount": layers,
        "layerNames": keyboard.layer_names(),
        "keys": keys.iter().map(|(key, row, col)| json!({
            "row": row, "col": col,
            "x": round(Some(key.x), 2), "y": round(Some(key.y), 2), "w": round(Some(key.width), 2),
        })).collect::<Vec<_>>(),
        "layers": layer_indexes.into_iter().map(|layer| json!({
            "layer": layer,
            "keycodes": keys.iter().map(|&(_, row, col)| {
                if row < rows && col < cols { id_at(keyboard, layer, row, col) } else { "KC_NO".to_owned() }
            }).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    }))
}

/// The entries of one list as `view` shows them, with their index.
fn entries<E>(
    values: &[pipette_js_json::Value],
    parse: impl Fn(&pipette_js_json::Value) -> Option<E>,
    view: impl Fn(&E) -> Value,
) -> Vec<Value> {
    values
        .iter()
        .enumerate()
        .filter_map(|(index, value)| {
            let mut entry = view(&parse(value)?);
            entry.as_object_mut()?.insert("index".into(), index.into());
            Some(entry)
        })
        .collect()
}

pub(crate) fn dynamic_entries(keyboard: &Keyboard) -> Value {
    let (data, table, counts) = (&keyboard.data, &keyboard.table, keyboard.dynamic_counts);
    json!({
        "counts": {
            "tapDance": counts.tap_dance,
            "combo": counts.combo,
            "keyOverride": counts.key_override,
            "altRepeatKey": counts.alt_repeat_key,
        },
        "tapDance": entries(&data.tap_dance_entries, |v| raw_tap_dance_entry(v).ok(), |e| tap_dance_view(e, table)),
        "combo": entries(&data.combo_entries, |v| raw_combo_entry(v).ok(), |e| combo_view(e, table)),
        "keyOverride": entries(&data.key_override_entries, |v| raw_key_override_entry(v).ok(), |e| key_override_view(e, table)),
        "altRepeatKey": entries(&data.alt_repeat_key_entries, |v| raw_alt_repeat_key_entry(v).ok(), |e| alt_repeat_key_view(e, table)),
    })
}

/// Macros in the `.vil` text form: per macro a list of actions,
/// `["text", "…"]`, `["tap"|"down"|"up", "KC_…", …]` or `["delay", ms]`.
pub(crate) fn macros(keyboard: &Keyboard) -> Value {
    let macros = keyboard.data.macros().unwrap_or_default();
    json!({
        "count": keyboard.data.macro_count,
        "bufferSize": keyboard.data.macro_buffer_size,
        "macros": macros.iter().enumerate().map(|(index, actions)| json!({
            "index": index,
            "actions": from_js(&macro_actions_to_value(actions, &keyboard.table)),
        })).collect::<Vec<_>>(),
    })
}

/// The value bytes of a setting the keyboard supports and has answered.
pub(crate) fn setting_bytes(keyboard: &Keyboard, qsid: u16) -> Option<Vec<u8>> {
    if !keyboard.data.supported_qsids.contains(&f64::from(qsid)) {
        return None;
    }
    keyboard.data.qmk_settings_values.get(&qsid.to_string())?;
    Some(keyboard.data.file_qmk_setting(qsid))
}

/// The little-endian value of a setting's bytes.
pub(crate) fn setting_value(bytes: &[u8], width: u8) -> u64 {
    bytes.iter().take(usize::from(width.min(8))).enumerate().map(|(i, &b)| u64::from(b) << (8 * i)).sum()
}

pub(crate) fn qmk_settings(keyboard: &Keyboard) -> Value {
    let mut settings = Vec::new();
    for tab in QMK_SETTINGS_TABS {
        for field in tab.fields {
            let Some(bytes) = setting_bytes(keyboard, field.qsid) else { continue };
            let raw = setting_value(&bytes, field.width.unwrap_or(1));
            let mut setting = Map::new();
            setting.insert("tab".into(), tab.name.into());
            setting.insert("title".into(), field.title.into());
            setting.insert("qsid".into(), field.qsid.into());
            if field.kind == QmkFieldKind::Boolean {
                let bit = field.bit.unwrap_or(0);
                setting.insert("bit".into(), bit.into());
                setting.insert("value".into(), ((raw >> bit) % 2 == 1).into());
            } else {
                setting.insert("value".into(), raw.into());
                if let Some(min) = field.min {
                    setting.insert("min".into(), min.into());
                }
                if let Some(max) = field.max {
                    setting.insert("max".into(), max.into());
                }
            }
            settings.push(Value::Object(setting));
        }
    }
    json!({ "settings": settings })
}

/// The lighting groups a keyboard's definition names.
pub(crate) struct LightingKind {
    pub name: String,
    pub backlight: bool,
    pub rgblight: bool,
    pub vialrgb: bool,
}

pub(crate) fn lighting_kind(keyboard: &Keyboard) -> LightingKind {
    let name = definition(keyboard).and_then(|d| d.lighting().map(str::to_owned));
    let name = name.unwrap_or_else(|| "none".into());
    LightingKind {
        backlight: matches!(name.as_str(), "qmk_backlight" | "qmk_backlight_rgblight"),
        rgblight: matches!(name.as_str(), "qmk_rgblight" | "qmk_backlight_rgblight"),
        vialrgb: name == "vialrgb" && keyboard.lighting.vialrgb_version == Some(1),
        name,
    }
}

pub(crate) fn lighting(keyboard: &Keyboard) -> Value {
    let kind = lighting_kind(keyboard);
    let values = &keyboard.lighting;
    let mut result = Map::new();
    result.insert("type".into(), kind.name.into());
    if kind.backlight {
        let backlight =
            json!({ "brightness": values.backlight_brightness, "effect": values.backlight_effect });
        result.insert("backlight".into(), backlight);
    }
    if kind.rgblight {
        result.insert(
            "rgblight".into(),
            json!({
                "brightness": values.rgblight_brightness,
                "effect": values.rgblight_effect,
                "effectName": RGBLIGHT.get(usize::from(values.rgblight_effect)).map(|&(name, _)| name),
                "effectSpeed": values.rgblight_effect_speed,
                "hue": values.rgblight_hue,
                "saturation": values.rgblight_sat,
            }),
        );
    }
    if kind.vialrgb {
        let name = |index: u16| VIALRGB.get(usize::from(index)).copied();
        result.insert(
            "vialRGB".into(),
            json!({
                "mode": values.vialrgb_mode,
                "modeName": name(values.vialrgb_mode),
                "speed": values.vialrgb_speed,
                "hue": values.vialrgb_hue,
                "saturation": values.vialrgb_sat,
                "value": values.vialrgb_val,
                "maxBrightness": values.vialrgb_max_brightness,
                "supportedModes": values.vialrgb_supported.iter()
                    .map(|&index| json!({ "index": index, "name": name(index) }))
                    .collect::<Vec<_>>(),
            }),
        );
    }
    Value::Object(result)
}

pub(crate) fn encoder_id(keyboard: &Keyboard, layer: u8, index: u8, direction: u8) -> String {
    let code = keyboard.keycode_of(layer, Slot::Encoder { index, direction });
    qmk_id(&keyboard.table, code.unwrap_or(0))
}

pub(crate) fn encoders(keyboard: &Keyboard) -> Value {
    let count = keyboard.data.encoder_count;
    let layers: Vec<Value> = (0..keyboard.layers())
        .filter_map(|layer| u8::try_from(layer).ok())
        .map(|layer| {
            let encoders: Vec<Value> = (0..count)
                .filter_map(|index| u8::try_from(index).ok())
                .map(|index| {
                    json!({
                        "index": index,
                        "cw": encoder_id(keyboard, layer, index, 0),
                        "ccw": encoder_id(keyboard, layer, index, 1),
                    })
                })
                .collect();
            json!({ "layer": layer, "encoders": encoders })
        })
        .collect();
    json!({ "encoderCount": count, "layers": if count > 0 { layers } else { Vec::new() } })
}

pub(crate) fn layout_options(keyboard: &Keyboard) -> Value {
    let labels = layout_labels(keyboard);
    let values = decode_layout_options(keyboard.data.layout_options as i64, &labels);
    let options: Vec<Value> = (0u32..)
        .zip(&labels)
        .map(|(index, label)| {
            let value = values.get(&index).copied().unwrap_or(0);
            match label {
                LayoutLabel::Toggle(name) => {
                    json!({ "index": index, "name": name, "kind": "boolean", "value": value == 1 })
                }
                LayoutLabel::Select(names) => {
                    let choices = names.get(1..).unwrap_or_default();
                    let selected = choices.get(value as usize);
                    let mut option = json!({
                        "index": index, "kind": "select", "choices": choices,
                        "value": value, "selected": selected,
                    });
                    if let (Some(name), Some(option)) = (names.first(), option.as_object_mut()) {
                        option.insert("name".into(), name.as_str().into());
                    }
                    option
                }
                LayoutLabel::Invalid => {
                    json!({ "index": index, "kind": "select", "choices": [], "value": value, "selected": null })
                }
            }
        })
        .collect();
    json!({ "packed": num(keyboard.data.layout_options), "options": options })
}
