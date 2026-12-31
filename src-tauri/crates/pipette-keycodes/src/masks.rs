// SPDX-License-Identifier: GPL-2.0-or-later
//! Taking composite keycodes apart and putting them together.

use std::sync::Arc;

use crate::keycode::{Category, Keycode};
use crate::protocol::{int32, numbers};
use crate::serialize::RESET_KEYCODE;
use crate::table::KeycodeTable;

/// Whether the number is a basic key with modifiers (0x0100-0x1FFF).
pub fn is_mod_mask_keycode(code: impl Into<i64>) -> bool {
    let code = code.into();
    (0x0100..=0x1fff).contains(&code)
}

/// Whether the number is a basic key, with or without modifiers.
pub fn is_modifiable_keycode(code: impl Into<i64>) -> bool {
    let code = code.into();
    (0..=0x1fff).contains(&code)
}

/// The 5-bit modifier mask in bits 8-12.
pub fn extract_mod_mask(code: impl Into<i64>) -> i64 {
    let code = code.into();
    i64::from((int32(code) >> 8) & 0x1f)
}

/// The basic key in bits 0-7.
pub fn extract_basic_key(code: impl Into<i64>) -> i64 {
    let code = code.into();
    i64::from(int32(code) & 0xff)
}

/// A basic key with a modifier mask; without modifiers, the basic key.
pub fn build_mod_mask_keycode(mod_mask: impl Into<i64>, basic_key: impl Into<i64>) -> i64 {
    let mod_mask = mod_mask.into();
    let basic_key = basic_key.into();
    if mod_mask == 0 {
        return extract_basic_key(basic_key);
    }
    i64::from((int32(mod_mask) & 0x1f) << 8) | extract_basic_key(basic_key)
}

/// The layer of a layer-tap keycode.
pub fn extract_lt_layer(code: impl Into<i64>) -> i64 {
    let code = code.into();
    i64::from((int32(code) >> 8) & 0x0f)
}

pub fn is_tap_dance_keycode(code: impl Into<i64>) -> bool {
    let code = code.into();
    int32(code) & 0xff00 == 0x5700
}

pub fn get_tap_dance_index(code: impl Into<i64>) -> i64 {
    let code = code.into();
    extract_basic_key(code)
}

impl KeycodeTable {
    fn base(&self, name: &str) -> i64 {
        numbers(self.protocol).code(name)
    }

    pub fn is_mod_tap_keycode(&self, code: impl Into<i64>) -> bool {
        let code = code.into();
        let base = self.base("QK_MOD_TAP");
        (base..base + 0x2000).contains(&code)
    }

    /// A mod-tap keycode; without modifiers, the basic key.
    pub fn build_mod_tap_keycode(&self, mod_mask: impl Into<i64>, basic_key: impl Into<i64>) -> i64 {
        let mod_mask = mod_mask.into();
        let basic_key = basic_key.into();
        if mod_mask == 0 {
            return extract_basic_key(basic_key);
        }
        self.base("QK_MOD_TAP") | build_mod_mask_keycode(mod_mask, basic_key)
    }

    pub fn is_lt_keycode(&self, code: impl Into<i64>) -> bool {
        let code = code.into();
        let base = self.base("QK_LAYER_TAP");
        (base..base + 0x1000).contains(&code)
    }

    pub fn build_lt_keycode(&self, layer: impl Into<i64>, basic_key: impl Into<i64>) -> i64 {
        let layer = layer.into();
        let basic_key = basic_key.into();
        self.base("QK_LAYER_TAP") | i64::from((int32(layer) & 0x0f) << 8) | extract_basic_key(basic_key)
    }

    /// Whether the number is a swap-hands-tap keycode.
    pub fn is_sht_keycode(&self, code: impl Into<i64>) -> bool {
        let code = code.into();
        let base = self.base("SH_T(kc)");
        (base..=base + 0xef).contains(&code)
    }

    pub fn build_sht_keycode(&self, basic_key: impl Into<i64>) -> i64 {
        let basic_key = basic_key.into();
        self.base("SH_T(kc)") | extract_basic_key(basic_key)
    }

    pub fn is_lm_keycode(&self, code: impl Into<i64>) -> bool {
        let code = code.into();
        numbers(self.protocol).is_layer_mod(code)
    }

    pub fn extract_lm_layer(&self, code: impl Into<i64>) -> i64 {
        let code = code.into();
        i64::from((int32(code) >> numbers(self.protocol).lm_shift) & 0x0f)
    }

    pub fn extract_lm_mod(&self, code: impl Into<i64>) -> i64 {
        let code = code.into();
        i64::from(int32(code) & numbers(self.protocol).lm_mask as i32)
    }

    pub fn build_lm_keycode(&self, layer: impl Into<i64>, mods: impl Into<i64>) -> i64 {
        let layer = layer.into();
        let mods = mods.into();
        let numbers = numbers(self.protocol);
        numbers.lm_base
            | i64::from((int32(layer) & 0x0f) << numbers.lm_shift)
            | i64::from(int32(mods) & numbers.lm_mask as i32)
    }

    /// The `MOD_` keycodes that fit the protocol's layer-mod mask. Protocol 5
    /// has four bits, which leaves out the right-hand modifiers.
    pub fn available_lm_mods(&self) -> Vec<Arc<Keycode>> {
        let numbers = numbers(self.protocol);
        self.keycodes(Category::LmMods)
            .iter()
            .filter(|kc| numbers.code(&kc.qmk_id) & !numbers.lm_mask == 0)
            .cloned()
            .collect()
    }

    /// Whether the number is the bootloader keycode.
    pub fn is_reset_keycode(&self, code: impl Into<i64>) -> bool {
        let code = code.into();
        self.serialize(code) == RESET_KEYCODE
    }

    pub fn is_macro_keycode(&self, code: impl Into<i64>) -> bool {
        let code = code.into();
        self.macro_index(code).is_some()
    }

    /// The macro that the number plays.
    pub fn macro_index(&self, code: impl Into<i64>) -> Option<u32> {
        let code = code.into();
        let name = self.serialize(code);
        let digits = name.strip_prefix('M')?;
        if !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        digits.parse().ok()
    }
}
