// SPDX-License-Identifier: GPL-2.0-or-later
// The Swap Hands keys of protocol 5, which the firmware of every protocol
// numbers alike, and the stand-ins that stored files can hold for them.

#![allow(clippy::unwrap_used)]

use std::collections::HashSet;

use pipette_keycodes::{KeyboardContext, KeycodeTable, convert_keycode};

fn table(protocol: i32) -> KeycodeTable {
    KeycodeTable::for_keyboard(&KeyboardContext {
        vial_protocol: protocol,
        layers: 4,
        macro_count: 16,
        tap_dance_count: 32,
        custom_keycodes: None,
        midi: String::new(),
        supported_features: HashSet::new(),
    })
    .unwrap()
}

#[test]
fn protocol_5_numbers_them_as_protocol_6_does() {
    let (v5, v6) = (table(5), table(6));
    for name in ["SH_TOGG", "SH_TT", "SH_MON", "SH_MOFF", "SH_OFF", "SH_ON", "SH_OS"] {
        assert_eq!(v5.deserialize(name), v6.deserialize(name), "{name}");
    }
    let names: Vec<String> = [0x56f0, 0x56f6, 0x5604].map(|code| v5.serialize(code)).into();
    assert_eq!(names, ["SH_TOGG", "SH_OS", "SH_T(KC_A)"]);
    assert_eq!(v5.serialize_for_c_export(0x5604), "SH_T(KC_A)");
}

#[test]
fn a_stand_in_of_a_file_is_read_as_the_key() {
    let v5 = table(5);
    let names: Vec<String> = [0x999d1, 0x999d7].map(|code| v5.serialize(code)).into();
    assert_eq!(names, ["SH_TOGG", "SH_OS"]);
    assert_eq!([0x999d1, 0x999d7].map(|code| convert_keycode(code, 5, 6)), [0x56f0, 0x56f6]);
    for code in [0x56f0, 0x56f6, 0x5604] {
        assert_eq!((convert_keycode(code, 5, 6), convert_keycode(code, 6, 5)), (code, code));
    }
}
