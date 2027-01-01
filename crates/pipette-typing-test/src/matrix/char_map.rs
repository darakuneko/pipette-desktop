// SPDX-License-Identifier: GPL-2.0-or-later
//! The character or action a keycode types on a US layout.

use pipette_keycodes::KeycodeTable;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharAction {
    Space,
    Backspace,
}

impl CharAction {
    pub fn as_str(self) -> &'static str {
        match self {
            CharAction::Space => "space",
            CharAction::Backspace => "backspace",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CharResult {
    Char(String),
    Action(CharAction),
}

fn special_action(qmk_id: &str) -> Option<CharAction> {
    match qmk_id {
        "KC_SPACE" | "KC_SPC" | "KC_ENTER" | "KC_ENT" => Some(CharAction::Space),
        "KC_BSPACE" | "KC_BSPC" => Some(CharAction::Backspace),
        _ => None,
    }
}

fn resolve_code(table: &KeycodeTable, code: u16) -> Option<CharResult> {
    let qmk_id = table.serialize(code);
    if let Some(action) = special_action(&qmk_id) {
        return Some(CharResult::Action(action));
    }
    let printable = table.find_by_qmk_id(&qmk_id)?.printable.filter(|p| !p.is_empty())?;
    Some(CharResult::Char(printable.to_owned()))
}

/// The layer of an `MO` keycode.
pub fn extract_mo_layer(code: u16) -> Option<u32> {
    matches!(code & 0xffe0, 0x5100 | 0x5220).then_some(u32::from(code & 0x1f))
}

/// The layer of an `LT` keycode.
pub fn extract_lt_layer(code: u16) -> Option<u32> {
    (code & 0xf000 == 0x4000).then_some(u32::from((code >> 8) & 0x0f))
}

/// The layer of an `LM` keycode.
pub fn extract_lm_layer(table: &KeycodeTable, code: u16) -> Option<u32> {
    let name = table.serialize(code);
    let (digits, _) = name.strip_prefix("LM")?.split_once('(')?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// Whether a keycode is `LT` or `MT`, which is a tap or a hold by how long
/// it is pressed.
pub fn is_tap_keycode(code: u16) -> bool {
    code & 0xf000 == 0x4000 || matches!(code & 0xe000, 0x2000 | 0x6000)
}

/// The character or action of a keycode, unshifted; for a tap-hold key that
/// of its tapped key.
pub fn resolve_char_from_keycode(table: &KeycodeTable, code: u16) -> Option<CharResult> {
    if let Some(direct) = resolve_code(table, code) {
        return Some(direct);
    }
    let inner = code & 0xff;
    if is_tap_keycode(code) && inner != 0 {
        return resolve_code(table, inner);
    }
    None
}

/// Whether a press of this keycode is followed by a `char` event. Enter is
/// left out: its event is named, not a character.
pub fn produces_char(table: &KeycodeTable, code: u16) -> bool {
    if matches!(table.serialize(code).as_str(), "KC_ENTER" | "KC_ENT") {
        return false;
    }
    resolve_char_from_keycode(table, code).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mod_tap_and_layer_tap_keys_of_both_protocols_are_tap_holds() {
        for protocol in [5, 6] {
            let table = KeycodeTable::new(protocol);
            for name in ["LSFT_T(KC_A)", "RCTL_T(KC_A)", "LT1(KC_A)"] {
                let code = u16::try_from(table.deserialize(name)).expect("keycode");
                assert!(is_tap_keycode(code), "{name} {protocol} {code:#x}");
            }
            assert!(!is_tap_keycode(4));
        }
    }
}
