// SPDX-License-Identifier: GPL-2.0-or-later
// Every command against the reports src/tauri-shim/protocol.ts sends and the
// values it returns (scripts/port-goldens/pipette-vial.ts).

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{Exchange, Replay};
use pipette_vial::{ECHO_RETRY_DELAY_MS, Protocol, ProtocolError};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Case {
    name: String,
    #[serde(rename = "fn")]
    function: String,
    args: Vec<Value>,
    #[serde(default)]
    ok: Value,
    error: Option<String>,
    exchanges: Vec<Exchange>,
}

fn arg<T: DeserializeOwned>(args: &[Value], index: usize) -> T {
    serde_json::from_value(args[index].clone()).expect("argument")
}

fn call(p: &Protocol<&Replay>, function: &str, a: &[Value]) -> Result<Value, ProtocolError> {
    Ok(match function {
        "getProtocolVersion" => json!(p.get_protocol_version()?),
        "getLayerCount" => json!(p.get_layer_count()?),
        "getKeymapBuffer" => json!(p.get_keymap_buffer(arg(a, 0), arg(a, 1))?),
        "setKeycode" => json!(p.set_keycode(arg(a, 0), arg(a, 1), arg(a, 2), arg(a, 3))?),
        "getLayoutOptions" => json!(p.get_layout_options()?),
        "setLayoutOptions" => json!(p.set_layout_options(arg(a, 0))?),
        "getMacroCount" => json!(p.get_macro_count()?),
        "getMacroBufferSize" => json!(p.get_macro_buffer_size()?),
        "getMacroBuffer" => json!(p.get_macro_buffer(arg(a, 0))?),
        "setMacroBuffer" => json!(p.set_macro_buffer(&arg::<Vec<u8>>(a, 0))?),
        "getLightingValue" => json!(p.get_lighting_value(arg(a, 0))?),
        "setLightingValue" => {
            let args: Vec<u8> = (1..a.len()).map(|i| arg(a, i)).collect();
            json!(p.set_lighting_value(arg(a, 0), &args)?)
        }
        "saveLighting" => json!(p.save_lighting()?),
        "getMatrixState" => json!(p.get_matrix_state()?),
        "getVialRGBInfo" => json!(p.get_vialrgb_info()?),
        "getVialRGBMode" => json!(p.get_vialrgb_mode()?),
        "getVialRGBSupported" => json!(p.get_vialrgb_supported()?),
        "setVialRGBMode" => {
            json!(p.set_vialrgb_mode(arg(a, 0), arg(a, 1), arg(a, 2), arg(a, 3), arg(a, 4))?)
        }
        "getKeyboardId" => json!(p.get_keyboard_id()?),
        "getDefinitionSize" => json!(p.get_definition_size()?),
        "getDefinitionRaw" => json!(p.get_definition_raw(arg(a, 0))?),
        "getEncoder" => json!(p.get_encoder(arg(a, 0), arg(a, 1))?),
        "setEncoder" => json!(p.set_encoder(arg(a, 0), arg(a, 1), arg(a, 2), arg(a, 3))?),
        "getUnlockStatus" => json!(p.get_unlock_status()?),
        "unlockStart" => json!(p.unlock_start()?),
        "unlockPoll" => json!(p.unlock_poll()?),
        "lock" => json!(p.lock()?),
        "getDynamicEntryCount" => json!(p.get_dynamic_entry_count()?),
        "getTapDance" => json!(p.get_tap_dance(arg(a, 0))?),
        "setTapDance" => json!(p.set_tap_dance(arg(a, 0), &arg(a, 1))?),
        "getCombo" => json!(p.get_combo(arg(a, 0))?),
        "setCombo" => json!(p.set_combo(arg(a, 0), &arg(a, 1))?),
        "getKeyOverride" => json!(p.get_key_override(arg(a, 0))?),
        "setKeyOverride" => json!(p.set_key_override(arg(a, 0), &arg(a, 1))?),
        "getAltRepeatKey" => json!(p.get_alt_repeat_key(arg(a, 0))?),
        "setAltRepeatKey" => json!(p.set_alt_repeat_key(arg(a, 0), &arg(a, 1))?),
        "qmkSettingsQuery" => json!(p.qmk_settings_query(arg(a, 0))?),
        "qmkSettingsGet" => json!(p.qmk_settings_get(arg(a, 0))?),
        "qmkSettingsSet" => json!(p.qmk_settings_set(arg(a, 0), &arg::<Vec<u8>>(a, 1))?),
        "qmkSettingsReset" => json!(p.qmk_settings_reset()?),
        other => panic!("unknown function {other}"),
    })
}

#[test]
fn every_command_matches_the_recorded_reports_and_results() {
    let cases: Vec<Case> = serde_json::from_str(include_str!("fixtures/protocol.json")).unwrap();
    assert!(!cases.is_empty());
    for case in cases {
        let sent = case.exchanges.len();
        let replay = Replay::new(case.exchanges);
        let sleeps = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&sleeps);
        let protocol = Protocol::with_sleeper(&replay, move |delay: Duration| {
            recorded.lock().unwrap().push(delay);
        });
        match (call(&protocol, &case.function, &case.args), case.error) {
            (Ok(value), None) => assert_eq!(value, case.ok, "{}", case.name),
            (Err(err), Some(expected)) => assert_eq!(err.to_string(), expected, "{}", case.name),
            (result, expected) => panic!("{}: got {result:?}, expected error {expected:?}", case.name),
        }
        replay.assert_used_up(&case.name);
        // One wait before each attempt after the first.
        let echo_checked = matches!(case.function.as_str(), "getDynamicEntryCount" | "qmkSettingsQuery");
        let waits = if echo_checked { sent - 1 } else { 0 };
        let delay = Duration::from_millis(ECHO_RETRY_DELAY_MS);
        assert_eq!(*sleeps.lock().unwrap(), vec![delay; waits], "{}", case.name);
    }
}

#[test]
fn an_oversized_definition_fails_without_reading_blocks() {
    let mut request = [0u8; 32];
    request[..2].copy_from_slice(&[0xfe, 0x01]);
    let mut response = [0u8; 32];
    response[..4].copy_from_slice(&u32::MAX.to_le_bytes());
    let replay = Replay::new(vec![Exchange {
        request: hex::encode(request),
        response: Some(hex::encode(response)),
        error: None,
    }]);
    let error = Protocol::new(&replay).get_definition().unwrap_err();
    assert_eq!(error.to_string(), "Failed to decompress keyboard definition");
    replay.assert_used_up("oversized definition");
}
