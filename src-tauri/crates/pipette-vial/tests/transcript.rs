// SPDX-License-Identifier: GPL-2.0-or-later
// The parsers against the virtual GPK60-63R's recorded reports, in the
// transcript's order (as protocol-virtual-device.test.ts does).

mod common;

use common::{Exchange, Replay};
use pipette_vial::{MSG_LEN, Protocol};
use serde::Deserialize;

#[derive(Deserialize)]
struct Transcript {
    events: Vec<Event>,
}

#[derive(Deserialize)]
struct Event {
    op: String,
    request: Option<String>,
    response: Option<String>,
    expected: Option<Expected>,
}

#[derive(Deserialize)]
struct Expected {
    unlocked: Option<bool>,
}

#[test]
fn replays_the_virtual_device_transcript_up_to_the_unlock() {
    let transcript: Transcript =
        serde_json::from_str(include_str!("../../pipette-virtual-device/tests/fixtures/transcript.json"))
            .unwrap();
    let unlocked_at = transcript
        .events
        .iter()
        .position(|e| e.op == "state" && e.expected.as_ref().and_then(|x| x.unlocked) == Some(true))
        .unwrap();
    let before_unlock = transcript.events[..unlocked_at].iter().filter(|e| e.op == "report").count();
    let replay = Replay::new(
        transcript
            .events
            .into_iter()
            .filter(|e| e.op == "report")
            .map(|e| Exchange { request: e.request.unwrap(), response: e.response, error: None })
            .collect(),
    );
    let p = Protocol::new(&replay);

    assert_eq!(p.get_protocol_version().unwrap(), 9);
    let id = p.get_keyboard_id().unwrap();
    assert_eq!(id.vial_protocol, 6);
    // "VIRTGPK\0" read as a little-endian 64-bit number.
    assert_eq!(id.uid, "0x004b504754524956");
    assert_eq!(p.get_layer_count().unwrap(), 4);
    assert_eq!(p.get_keymap_buffer(0, 28).unwrap().len(), 28);

    let status = p.get_unlock_status().unwrap();
    assert!(!status.unlocked);
    assert_eq!(status.keys, [(0, 0), (0, 1)]);

    let size = p.get_definition_size().unwrap();
    assert_eq!(size, 0x18d);
    let raw = p.get_definition_raw(size).unwrap();
    assert_eq!(raw.len(), size as usize);
    // LZMA-alone header: properties byte 0x5d.
    assert_eq!(raw[0], 0x5d);

    let counts = p.get_dynamic_entry_count().unwrap();
    assert_eq!(
        (counts.tap_dance, counts.combo, counts.key_override, counts.alt_repeat_key, counts.feature_flags),
        (32, 32, 32, 32, 3)
    );

    let tap_dance = p.get_tap_dance(0).unwrap();
    assert!(tap_dance.on_tap != 0 && tap_dance.on_hold != 0);
    let combo = p.get_combo(0).unwrap();
    assert!(combo.key1 != 0 && combo.key2 != 0 && combo.output != 0);
    let key_override = p.get_key_override(0).unwrap();
    assert!(key_override.enabled && key_override.trigger_key != 0 && key_override.replacement_key != 0);
    let alt = p.get_alt_repeat_key(0).unwrap();
    assert!(alt.enabled && alt.last_key != 0 && alt.alt_key != 0);

    let page = p.qmk_settings_query(0).unwrap();
    assert_eq!(page.len(), MSG_LEN);
    assert_eq!(u16::from_le_bytes([page[0], page[1]]), 1);

    let tapping_term = |p: &Protocol<&Replay>| {
        let value = p.qmk_settings_get(7).unwrap();
        u16::from_le_bytes([value[0], value[1]])
    };
    assert_eq!(tapping_term(&p), 200);
    p.qmk_settings_set(7, &300u16.to_le_bytes()).unwrap();
    assert_eq!(tapping_term(&p), 300);
    p.qmk_settings_reset().unwrap();
    assert_eq!(tapping_term(&p), 200);

    let info = p.get_vialrgb_info().unwrap();
    assert_eq!((info.version, info.max_brightness), (1, 255));
    p.get_vialrgb_mode().unwrap();
    let mut supported = p.get_vialrgb_supported().unwrap();
    supported.sort_unstable();
    assert_eq!(supported, std::iter::once(0).chain(2..=26).collect::<Vec<u16>>());

    p.unlock_start().unwrap();
    let mut unlocked = false;
    for _ in 0..3 {
        if unlocked {
            break;
        }
        unlocked = p.unlock_poll().unwrap()[0] == 1;
    }
    assert!(unlocked);
    assert!(p.get_unlock_status().unwrap().unlocked);
    assert_eq!(replay.used(), before_unlock);
}
