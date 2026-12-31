// SPDX-License-Identifier: GPL-2.0-or-later
//! Reading a name that may name nothing, and the numbers a keyboard takes.

#![allow(clippy::unwrap_used)]

mod common;

use common::{array, int, parse, text};
use pipette_keycodes::{KeyboardContext, KeycodeTable};
use serde_json::Value;

fn misc() -> Value {
    parse(include_str!("fixtures/misc.json"))
}

#[test]
fn a_name_the_keyboard_lacks_still_has_its_number() {
    let t = KeycodeTable::default();
    for name in ["M1", "USER20", "LT20(kc)"] {
        assert_eq!(t.deserialize(name), 0, "{name}");
        assert_eq!(t.try_deserialize(name), t.resolve(name), "{name}");
    }
    assert_eq!(t.try_deserialize("M1"), Some(0x7701));
    assert_eq!(t.with_protocol(Some(5)).try_deserialize("M1"), Some(0x5f13));
}

#[test]
fn text_that_names_nothing_has_no_number() {
    let t = KeycodeTable::default();
    for text in ["", "NONEXISTENT_KEY", "LSFT(M1)", "KC_A KC_B", "KC_A#", "LM99(KC_A)"] {
        assert_eq!(t.try_deserialize(text), None, "{text:?}");
    }
    // A keycode or an expression whose number is 0.
    for text in ["KC_NO", "0", "1 - 1", "LSFT(KC_NO) & 0"] {
        assert_eq!(t.try_deserialize(text), Some(0), "{text:?}");
    }
}

#[test]
fn every_name_that_deserialize_reads_is_read_the_same() {
    for protocol in [5, 6] {
        let t = KeycodeTable::new(protocol);
        let version = if protocol == 6 { "v6" } else { "v5" };
        for row in array(&misc()["tables"][version]["kc"]) {
            let name = text(&row[0]);
            let number = t.deserialize(name);
            let tried = t.try_deserialize(name);
            if number == 0 {
                assert_eq!(tried, Some(int(&row[1])), "{protocol}: {name}");
            } else {
                assert_eq!(tried, Some(number), "{protocol}: {name}");
            }
        }
    }
}

#[test]
fn a_keyboard_takes_16_bits_but_no_stand_in() {
    let (v5, v6) = (KeycodeTable::new(5), KeycodeTable::new(6));
    for row in array(&misc()["tables"]["v5"]["kc"]) {
        let code = int(&row[1]);
        let takes = (code < 0x9990).then_some(code as u16);
        assert_eq!(v5.keyboard_code(code), takes, "{}", text(&row[0]));
    }
    for row in array(&misc()["tables"]["v6"]["kc"]) {
        let code = int(&row[1]);
        assert_eq!(v6.keyboard_code(code), Some(code as u16), "{}", text(&row[0]));
    }
    // 0x999f is QK_LAYER_LOCK's stand-in; the numbers after it are plain.
    assert_eq!(v5.keyboard_code(0x999f), None);
    assert_eq!(v6.keyboard_code(0x999f), Some(0x999f));
    for code in [0x998f, 0x99a0, 0xffff_u16] {
        assert_eq!(v5.keyboard_code(code), Some(code));
    }
    for t in [&v5, &v6] {
        for code in [-1, 0x10000, 0x99a10, i64::from(i32::MAX)] {
            assert_eq!(t.keyboard_code(code), None, "{code:#x}");
        }
    }
}

#[test]
fn a_context_is_of_the_default_protocol() {
    let context = KeyboardContext::default();
    assert_eq!(context.vial_protocol, KeycodeTable::default().protocol());
    assert_eq!(KeycodeTable::for_keyboard(&context).unwrap().serialize(0x7c00_u16), "QK_BOOT");
}

#[test]
fn the_nkro_and_ee_hands_keys_have_their_names_and_labels() {
    for protocol in [5, 6] {
        let t = KeycodeTable::new(protocol);
        for (name, c_name, label) in [
            ("MAGIC_HOST_NKRO", "NK_ON", "NKRO On"),
            ("MAGIC_UNHOST_NKRO", "NK_OFF", "NKRO Off"),
            ("MAGIC_TOGGLE_NKRO", "NK_TOGG", "NKRO Toggle"),
            ("MAGIC_EE_HANDS_LEFT", "EH_LEFT", "EEH Left"),
            ("MAGIC_EE_HANDS_RIGHT", "EH_RGHT", "EEH Right"),
        ] {
            let code = t.deserialize(name);
            assert_eq!(t.serialize(code), name, "protocol {protocol}");
            assert_eq!(t.serialize_for_c_export(code), c_name, "protocol {protocol}");
            assert_eq!(t.code_to_label(code), label, "protocol {protocol}");
        }
    }
}
