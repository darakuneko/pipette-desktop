// SPDX-License-Identifier: GPL-2.0-or-later
//! Keycode numbers of one Vial protocol as those of another. Protocol 6
//! numbers most keycodes above the basic ones, and the mouse keys,
//! differently from the protocols before it; the names are the same.

use std::collections::HashMap;
use std::sync::LazyLock;

use crate::protocol::{Numbers, V5_STAND_IN_MIN, int32, numbers};

const V6: i32 = 6;
const SWAP_HANDS: i64 = 0x5600;
const SWAP_HANDS_KEYS: i64 = 0xf0;

/// `code`, with the stand-in that stored files can hold for SH_TOGG to SH_OS
/// (0x999d1 to 0x999d7) as the number of the key.
pub(crate) fn swap_hands_from_stand_in(code: i64) -> i64 {
    match code {
        0x999d1..=0x999d7 => SWAP_HANDS + SWAP_HANDS_KEYS + code - 0x999d1,
        _ => code,
    }
}

/// Whether `protocol` is a Vial protocol a keyboard reports. A stored file can
/// also hold -1 or 9, which do not say how its keycodes are numbered.
pub fn is_known_vial_protocol(protocol: Option<i32>) -> bool {
    protocol.is_some_and(|p| (0..=V6).contains(&p))
}

/// Whether both protocols are known and number their keycodes differently.
pub fn keycodes_differ(from: Option<i32>, to: i32) -> bool {
    is_known_vial_protocol(from) && is_known_vial_protocol(Some(to)) && (from == Some(V6)) != (to == V6)
}

/// Whether `name` of a table is a key with a number of its own. Not so the
/// parts of keycodes, the start of the TO range and the templates of masked
/// keys, nor macros from 128 and TO from layer 16, whose numbers other keys
/// have in protocol 5.
fn is_keycode_name(name: &str) -> bool {
    if name.starts_with("MOD_") || name.starts_with("QMK_") || name == "QK_TO" || name.ends_with("(kc)") {
        return false;
    }
    let below = |digits: &str, limit: u32| {
        let number = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
        !number || digits.parse::<u32>().is_ok_and(|n| n < limit)
    };
    if let Some(rest) = name.strip_prefix("TO(") {
        below(rest.strip_suffix(')').unwrap_or(rest), 16)
    } else if let Some(rest) = name.strip_prefix('M') {
        below(rest.strip_suffix(')').unwrap_or(rest), 128)
    } else {
        true
    }
}

fn build_names(numbers: &Numbers) -> HashMap<i64, &'static str> {
    let mut names = HashMap::new();
    for &(name, code) in numbers.list {
        // Protocol 5 gives USER00-USER17 the numbers of M110-M127.
        if is_keycode_name(name) {
            if name.starts_with("USER") {
                names.insert(i64::from(code), name);
            } else {
                names.entry(i64::from(code)).or_insert(name);
            }
        }
    }
    names
}

static NAMES_V5: LazyLock<HashMap<i64, &str>> = LazyLock::new(|| build_names(numbers(5)));
static NAMES_V6: LazyLock<HashMap<i64, &str>> = LazyLock::new(|| build_names(numbers(V6)));

fn names_of(protocol: i32) -> &'static HashMap<i64, &'static str> {
    if protocol == V6 { &NAMES_V6 } else { &NAMES_V5 }
}

/// `code` of protocol `from` as the same key in protocol `to`: KC_NO when
/// `to` lacks the key. A number without a name stays as it is, unless it is
/// another key in `to`; so does any number of a protocol that is not known.
pub fn convert_keycode(code: impl Into<i64>, from: i32, to: i32) -> i64 {
    let code = code.into();
    if !keycodes_differ(Some(from), to) {
        return code;
    }
    if from != V6 && swap_hands_from_stand_in(code) != code {
        return swap_hands_from_stand_in(code);
    }
    let (source, target) = (numbers(from), numbers(to));
    let inner = i64::from(int32(code) & 0xff);
    let outer = code - inner;

    // SH_T(kc) and, from 0xf0, the SH_ keys have the same numbers in every
    // protocol; the key inside SH_T(kc) may not.
    if outer == SWAP_HANDS {
        if inner >= SWAP_HANDS_KEYS {
            return code;
        }
        let key = convert_keycode(inner, from, to);
        return if key < SWAP_HANDS_KEYS { outer | key } else { 0 };
    }

    // LM(layer, mod) has its own layout: a layer shifted by the mods' width.
    if source.is_layer_mod(code) {
        let mods = code & source.lm_mask;
        if mods > target.lm_mask {
            return 0;
        }
        let layer = (code - source.lm_base) >> source.lm_shift;
        return target.lm_base | (layer << target.lm_shift) | mods;
    }

    if let Some(template) = source.templates.get(&outer) {
        return target.code(template) | convert_keycode(inner, from, to);
    }

    let Some(name) = names_of(from).get(&code) else {
        let is_other_key = names_of(to).contains_key(&code)
            || target.templates.contains_key(&outer)
            || target.is_layer_mod(code);
        return if is_other_key { 0 } else { code };
    };
    let converted = target.code(name);
    if to == V6 || converted < V5_STAND_IN_MIN { converted } else { 0 }
}
