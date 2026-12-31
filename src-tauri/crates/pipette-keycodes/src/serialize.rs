// SPDX-License-Identifier: GPL-2.0-or-later
//! Numbers to names and names to numbers.

use crate::convert::swap_hands_from_stand_in;
use crate::keycode::{Category, Keycode};
use crate::protocol::{int32, numbers};
use crate::table::KeycodeTable;

/// The name of the bootloader keycode, whose number depends on the protocol.
pub const RESET_KEYCODE: &str = "QK_BOOT";

/// Masked keycodes that vial-qmk does not define, so that keymap.c cannot
/// use their names.
const NOT_IN_VIAL_QMK_OUTER_MASKS: [&str; 16] = [
    "LCSG(kc)",
    "LSAG(kc)",
    "RCA(kc)",
    "RMEH(kc)",
    "RCSG(kc)",
    "RCAG(kc)",
    "RSAG(kc)",
    "RHYPR(kc)",
    "LCSG_T(kc)",
    "LSAG_T(kc)",
    "RCA_T(kc)",
    "RCSG_T(kc)",
    "RSAG_T(kc)",
    "RMEH_T(kc)",
    "RALL_T(kc)",
    "RCAG_T(kc)",
];

fn hex(code: i64) -> String {
    let sign = if code < 0 { "-" } else { "" };
    format!("0x{sign}{:x}", code.unsigned_abs())
}

fn qmk_name(keycode: &Keycode) -> &str {
    &keycode.qmk_id
}

fn c_export_name(keycode: &Keycode) -> &str {
    keycode.c_export_id.as_deref().unwrap_or(&keycode.qmk_id)
}

impl KeycodeTable {
    /// The name of a number: a keycode name, a masked form such as
    /// `LSFT(KC_A)`, or hexadecimal.
    pub fn serialize(&self, code: impl Into<i64>) -> String {
        self.serialize_as(code.into(), qmk_name)
    }

    /// The name of a number as keymap.c can compile it.
    pub fn serialize_for_c_export(&self, code: impl Into<i64>) -> String {
        let code = code.into();
        let numbers = numbers(self.protocol);
        let outer = i64::from(int32(code) & 0xff00);
        if numbers.masked.contains(&outer)
            && let Some(kc) = self.raw.get(&outer)
            && NOT_IN_VIAL_QMK_OUTER_MASKS.contains(&qmk_name(kc))
        {
            return hex(code);
        }
        to_qmk_c_export_form(self.serialize_as(code, c_export_name))
    }

    fn serialize_as(&self, code: i64, name: fn(&Keycode) -> &str) -> String {
        let numbers = numbers(self.protocol);
        let code = if self.protocol == 6 { code } else { swap_hands_from_stand_in(code) };
        // The SH_ keys are inside SH_T's range, whatever key their low byte is.
        let swap_keys = numbers.code("SH_TOGG")..=numbers.code("SH_OS");
        if swap_keys.contains(&code)
            && let Some(kc) = self.raw.get(&code)
        {
            return name(kc).to_string();
        }
        if let Some(layer_mod) = self.serialize_layer_mod(code) {
            return layer_mod;
        }
        let outer_code = i64::from(int32(code) & 0xff00);
        if !numbers.masked.contains(&outer_code) {
            if let Some(kc) = self.raw.get(&code) {
                return name(kc).to_string();
            }
            return hex(code);
        }
        let inner_code = i64::from(int32(code) & 0x00ff);
        let outer = self.raw.get(&outer_code);
        let inner = self.raw.get(&inner_code);
        if let (Some(outer), Some(inner)) = (outer, inner) {
            return name(outer).replacen("kc", name(inner), 1);
        }
        if let Some(kc) = self.raw.get(&code) {
            return name(kc).to_string();
        }
        // The table lists no keycode for the outer number (LT of a keyboard
        // with fewer layers), but the protocol still says which mask it is.
        if let Some(template) = numbers.templates.get(&outer_code) {
            let inner = inner.map_or_else(|| hex(inner_code), |kc| name(kc).to_string());
            return template.replacen("kc", &inner, 1);
        }
        hex(code)
    }

    /// `LM<layer>(<mods>)`, which has a bit layout of its own.
    fn serialize_layer_mod(&self, code: i64) -> Option<String> {
        let numbers = numbers(self.protocol);
        if !numbers.is_layer_mod(code) {
            return None;
        }
        let layer = (int32(code) >> numbers.lm_shift) & 0x0f;
        let mods = code & numbers.lm_mask;
        let name =
            self.keycodes(Category::LmMods).iter().rev().find(|kc| numbers.get(&kc.qmk_id) == Some(mods));
        Some(match name {
            Some(kc) => format!("LM{layer}({})", kc.qmk_id),
            None => format!("LM{layer}({})", hex(mods)),
        })
    }

    /// The number of a keycode name or Any keycode expression; 0 when it is
    /// neither.
    pub fn deserialize(&self, value: &str) -> i64 {
        match self.core.registry.get(value) {
            Some(kc) => numbers(self.protocol).code(&kc.qmk_id),
            None => self.decode_any_keycode(value),
        }
    }

    /// The number of a text that names one: a keycode name, an Any keycode
    /// expression, or a name of the protocol tables that the keyboard does not
    /// have (`M1` or `USER20` without it). `None` for any other text, which
    /// [`Self::deserialize`] reads as 0.
    pub fn try_deserialize(&self, value: &str) -> Option<i64> {
        match self.core.registry.get(value) {
            Some(kc) => self.resolve(&kc.qmk_id),
            None => self.evaluate(value).or_else(|| self.resolve(value)),
        }
    }

    /// The name that [`Self::serialize`] gives the number of `code`.
    pub fn normalize(&self, code: &str) -> String {
        self.serialize(self.deserialize(code))
    }
}

/// `text` as `(op, digits, rest)` when it is `LT<digits><rest>` or
/// `LM<digits><rest>`.
pub(crate) fn split_layer_op(text: &str) -> Option<(&str, &str, &str)> {
    if !(text.starts_with("LT") || text.starts_with("LM")) {
        return None;
    }
    let (op, rest) = text.split_at(2);
    let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if digits == 0 {
        return None;
    }
    let (digits, rest) = rest.split_at(digits);
    Some((op, digits, rest))
}

/// The inside of `(...)`, which is not empty and on one line.
pub(crate) fn parenthesized(text: &str) -> Option<&str> {
    let inner = text.strip_prefix('(')?.strip_suffix(')')?;
    let one_line = !inner.contains(['\n', '\r', '\u{2028}', '\u{2029}']);
    (!inner.is_empty() && one_line).then_some(inner)
}

/// keymap.c defines `LT(layer, kc)` and `LM(layer, mod)`, not the forms with
/// the layer in the name.
fn to_qmk_c_export_form(name: String) -> String {
    let rewritten = split_layer_op(&name)
        .and_then(|(op, layer, rest)| parenthesized(rest).map(|inner| format!("{op}({layer}, {inner})")));
    rewritten.unwrap_or(name)
}
