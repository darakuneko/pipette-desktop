// SPDX-License-Identifier: GPL-2.0-or-later
//! Which numbers can stand for a keycode in input that a person types or
//! imports. A value needs no keycode name: the keyboard takes any 16-bit one.

/// Protocol below which a macro holds one-byte keycodes only.
const VIAL_PROTOCOL_ADVANCED_MACROS: i32 = 2;

const UINT16_MAX: i64 = 0xffff;

// Protocol 5 gives the keys it lacks stand-in numbers above 16 bits too, so
// that their names survive a round trip through stored data.
const V5_WIDE_STAND_IN_MIN: i64 = 0x99900;
const V5_WIDE_STAND_IN_MAX: i64 = 0x99aff;

/// Whether `code` is 16 bits or a protocol 5 stand-in.
pub fn is_keycode_number(code: impl Into<i64>) -> bool {
    let code = code.into();
    (0..=UINT16_MAX).contains(&code) || (V5_WIDE_STAND_IN_MIN..=V5_WIDE_STAND_IN_MAX).contains(&code)
}

/// Whether a macro on a `vial_protocol` keyboard can hold `code`. The macro
/// format holds 16 bits, so not a v5 stand-in, and reads a stored 0xFFxx as
/// `xx << 8`, so 0xFF01-0xFFFF cannot be written either; below the advanced
/// macro protocol a keycode is one byte.
pub fn is_macro_keycode_number(code: impl Into<i64>, vial_protocol: i32) -> bool {
    let code = code.into();
    if !is_keycode_number(code) {
        return false;
    }
    if vial_protocol < VIAL_PROTOCOL_ADVANCED_MACROS {
        return code <= 0xff;
    }
    code <= 0xff00
}

/// [`is_keycode_number`] for a number read from JSON, which may have a
/// fraction.
pub fn is_keycode_value(value: f64) -> bool {
    value.fract() == 0.0 && is_keycode_number(value as i64)
}
