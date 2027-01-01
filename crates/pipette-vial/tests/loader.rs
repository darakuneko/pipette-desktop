// SPDX-License-Identifier: GPL-2.0-or-later
// The load sequence against the reports, progress and state of
// useKeyboardReload / loadDummy (scripts/port-goldens/pipette-vial.ts).

#![allow(clippy::unwrap_used)]

mod common;

use common::{Exchange, Replay};
use pipette_vial::{
    Definition, Geometry, LoadCause, LoadEvent, LoadFailure, LoadedKeyboard, Protocol, load_dummy,
    load_keyboard,
};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Fixture {
    reload: Vec<Reload>,
    dummy: Vec<Dummy>,
}

#[derive(Deserialize)]
struct Reload {
    name: String,
    geometry: Option<RecordedGeometry>,
    events: Vec<Value>,
    state: Option<Value>,
    failure: Option<Value>,
    exchanges: Vec<Exchange>,
}

#[derive(Deserialize)]
struct Dummy {
    definition: String,
    geometry: RecordedGeometry,
    state: Value,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RecordedGeometry {
    #[serde(default)]
    rows: u32,
    #[serde(default)]
    cols: u32,
    #[serde(default)]
    encoder_count: u32,
    error: Option<String>,
}

impl RecordedGeometry {
    fn parse(&self) -> Result<Geometry, String> {
        match &self.error {
            Some(error) => Err(error.clone()),
            None => Ok(Geometry { rows: self.rows, cols: self.cols, encoder_count: self.encoder_count }),
        }
    }
}

/// The fields of `KeyboardState` a load fills.
fn state(k: &LoadedKeyboard) -> Value {
    let l = &k.lighting;
    json!({
        "isDummy": k.is_dummy,
        "viaProtocol": k.via_protocol.map_or(-1, i64::from),
        "vialProtocol": k.vial_protocol.map_or(-1, i64::from),
        "uid": k.uid,
        "layers": k.layers,
        "rows": k.rows,
        "cols": k.cols,
        "encoderCount": k.encoder_count,
        "layoutOptions": k.layout_options,
        "keymap": k.keymap,
        "encoders": k.encoders,
        "macroCount": k.macro_count,
        "macroBufferSize": k.macro_buffer_size,
        "macroBuffer": k.macro_buffer,
        "dynamicCounts": k.dynamic_counts,
        "tapDanceEntries": k.tap_dance_entries,
        "comboEntries": k.combo_entries,
        "keyOverrideEntries": k.key_override_entries,
        "altRepeatKeyEntries": k.alt_repeat_key_entries,
        "supportedQsids": k.supported_qsids,
        "qmkSettingsValues": k.qmk_settings_values,
        "unlockStatus": k.unlock_status,
        "connectionWarning": k.connection_warning.map(|w| w.key()),
        "lighting": {
            "backlightBrightness": l.backlight_brightness,
            "backlightEffect": l.backlight_effect,
            "rgblightBrightness": l.rgblight_brightness,
            "rgblightEffect": l.rgblight_effect,
            "rgblightEffectSpeed": l.rgblight_effect_speed,
            "rgblightHue": l.rgblight_hue,
            "rgblightSat": l.rgblight_sat,
            "vialrgbVersion": l.vialrgb_version.map_or(-1, i64::from),
            "vialrgbMaxBrightness": l.vialrgb_max_brightness,
            "vialrgbSupported": l.vialrgb_supported,
            "vialrgbMode": l.vialrgb_mode,
            "vialrgbSpeed": l.vialrgb_speed,
            "vialrgbHue": l.vialrgb_hue,
            "vialrgbSat": l.vialrgb_sat,
            "vialrgbVal": l.vialrgb_val,
        },
    })
}

fn fixture() -> Fixture {
    serde_json::from_str(include_str!("fixtures/loader.json")).unwrap()
}

#[test]
fn loads_each_recorded_keyboard_like_the_reload_hook() {
    for case in fixture().reload {
        let name = case.name;
        let replay = Replay::new(case.exchanges);
        let protocol = Protocol::with_sleeper(&replay, |_| {});
        let recorded = case.geometry;
        let geometry = |definition: &Definition| {
            assert!(definition.value.as_object().is_some(), "{name}");
            recorded.as_ref().expect("recorded geometry").parse()
        };
        let mut events = Vec::new();
        let result = load_keyboard(&protocol, &geometry, &mut |event| {
            events.push(match event {
                LoadEvent::Phase(phase) => json!({ "phase": phase.key() }),
                LoadEvent::Uid(uid) => json!({ "uid": uid }),
            });
        });
        assert_eq!(events, case.events, "{name}");
        match result {
            Ok(keyboard) => assert_eq!(Some(state(&keyboard)), case.state, "{name}"),
            Err(error) => {
                let reason = match error.reason {
                    LoadFailure::NotVial => "notVial",
                    LoadFailure::LoadFailed => "loadFailed",
                };
                let actual = json!({ "reason": reason, "phase": error.phase.key() });
                assert_eq!(Some(actual), case.failure, "{name}: {error}");
            }
        }
        replay.assert_used_up(&name);
    }
}

#[test]
fn builds_the_dummy_keyboard_like_load_dummy() {
    for case in fixture().dummy {
        let definition = Definition::from_json(case.definition.clone()).unwrap();
        let geometry = |_: &Definition| case.geometry.parse();
        let keyboard = load_dummy(definition, &geometry).unwrap();
        assert_eq!(state(&keyboard), case.state, "{}", case.definition);
    }
}

#[test]
fn a_dummy_keyboard_of_absurd_size_is_refused() {
    let definition = Definition::from_json("{}".to_owned()).unwrap();
    let geometry = |_: &Definition| Ok(Geometry { rows: u32::MAX, cols: u32::MAX, encoder_count: 0 });
    assert!(matches!(load_dummy(definition, &geometry), Err(LoadCause::TooLarge)));
}

#[test]
fn keycode_and_encoder_lookups_follow_the_layer_major_order() {
    let definition = Definition::from_json("{}".to_owned()).unwrap();
    let geometry = |_: &Definition| Ok(Geometry { rows: 2, cols: 3, encoder_count: 2 });
    let mut keyboard = load_dummy(definition, &geometry).unwrap();
    keyboard.keymap = (0..24).collect();
    keyboard.encoders = (0..8).map(|i| [i, i + 100]).collect();
    assert_eq!(keyboard.keycode(1, 1, 2), Some(11));
    assert_eq!(keyboard.keycode(0, 0, 3), None);
    assert_eq!(keyboard.keycode(4, 0, 0), None);
    assert_eq!(keyboard.encoder(1, 1), Some([3, 103]));
    assert_eq!(keyboard.encoder(0, 2), None);
}
