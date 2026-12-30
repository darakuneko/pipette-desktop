// SPDX-License-Identifier: GPL-2.0-or-later
//! Dynamic entries as the JSON objects a file holds, and as the values a
//! write puts on a keyboard.
//!
//! A file's entry keeps JSON numbers: a protocol 5 file holds stand-in
//! keycodes above 16 bits.

use pipette_js_json::Value;
use pipette_keycodes::KeycodeTable;
use pipette_vial::{AltRepeatKeyEntry, ComboEntry, KeyOverrideEntry, TapDanceEntry};

use crate::js;
use crate::vil_macros::VilDataError;

fn num(n: impl Into<f64>) -> Option<Value> {
    Some(js::num(n.into()))
}

pub fn tap_dance_value(e: &TapDanceEntry) -> Value {
    Value::Object(js::object([
        ("onTap", num(e.on_tap)),
        ("onHold", num(e.on_hold)),
        ("onDoubleTap", num(e.on_double_tap)),
        ("onTapHold", num(e.on_tap_hold)),
        ("tappingTerm", num(e.tapping_term)),
    ]))
}

pub fn combo_value(e: &ComboEntry) -> Value {
    Value::Object(js::object([
        ("key1", num(e.key1)),
        ("key2", num(e.key2)),
        ("key3", num(e.key3)),
        ("key4", num(e.key4)),
        ("output", num(e.output)),
    ]))
}

pub fn key_override_value(e: &KeyOverrideEntry) -> Value {
    Value::Object(js::object([
        ("triggerKey", num(e.trigger_key)),
        ("replacementKey", num(e.replacement_key)),
        ("layers", num(e.layers)),
        ("triggerMods", num(e.trigger_mods)),
        ("negativeMods", num(e.negative_mods)),
        ("suppressedMods", num(e.suppressed_mods)),
        ("options", num(e.options)),
        ("enabled", Some(Value::Bool(e.enabled))),
    ]))
}

pub fn alt_repeat_key_value(e: &AltRepeatKeyEntry) -> Value {
    Value::Object(js::object([
        ("lastKey", num(e.last_key)),
        ("altKey", num(e.alt_key)),
        ("allowedMods", num(e.allowed_mods)),
        ("options", num(e.options)),
        ("enabled", Some(Value::Bool(e.enabled))),
    ]))
}

/// The fields of an entry as the packet of a write takes them. Reading a
/// field of `null` throws.
struct Fields<'a>(&'a Value);

impl<'a> Fields<'a> {
    fn new(entry: &'a Value) -> Result<Self, VilDataError> {
        match entry {
            Value::Null => Err(VilDataError::Entry),
            entry => Ok(Self(entry)),
        }
    }

    fn keycode(&self, field: &str, table: &KeycodeTable) -> Option<u16> {
        keyboard_keycode(js::property(Some(self.0), field), table)
    }

    fn word(&self, field: &str) -> u16 {
        js::to_word(js::property(Some(self.0), field))
    }

    fn number(&self, field: &str) -> f64 {
        js::to_number(js::property(Some(self.0), field))
    }

    fn byte(&self, field: &str) -> u8 {
        js::to_byte(self.number(field))
    }

    fn options(&self, mask: u8) -> u8 {
        self.byte("options") & mask
    }

    fn enabled(&self) -> bool {
        js::truthy(js::property(Some(self.0), "enabled"))
    }
}

/// The keycode a write of `value` sets on a keyboard of `table`: `None` for
/// what is no number of one of its keys (not a number, a fraction, one outside
/// 16 bits, a stand-in of a key the protocol lacks).
pub fn keyboard_keycode(value: Option<&Value>, table: &KeycodeTable) -> Option<u16> {
    let code = js::number(value).filter(|n| js::is_integer(*n))?;
    table.keyboard_code(code as i64)
}

/// The entry to write, or `None` when one of its keycodes is not a key of the
/// keyboard: writing another number would set another key.
pub fn tap_dance_entry(entry: &Value, table: &KeycodeTable) -> Result<Option<TapDanceEntry>, VilDataError> {
    let f = Fields::new(entry)?;
    let key = |field| f.keycode(field, table);
    let (Some(on_tap), Some(on_hold), Some(on_double_tap), Some(on_tap_hold)) =
        (key("onTap"), key("onHold"), key("onDoubleTap"), key("onTapHold"))
    else {
        return Ok(None);
    };
    let tapping_term = f.word("tappingTerm");
    Ok(Some(TapDanceEntry { on_tap, on_hold, on_double_tap, on_tap_hold, tapping_term }))
}

/// As [`tap_dance_entry`].
pub fn combo_entry(entry: &Value, table: &KeycodeTable) -> Result<Option<ComboEntry>, VilDataError> {
    let f = Fields::new(entry)?;
    let key = |field| f.keycode(field, table);
    let (Some(key1), Some(key2), Some(key3), Some(key4), Some(output)) =
        (key("key1"), key("key2"), key("key3"), key("key4"), key("output"))
    else {
        return Ok(None);
    };
    Ok(Some(ComboEntry { key1, key2, key3, key4, output }))
}

/// As [`tap_dance_entry`].
pub fn key_override_entry(
    entry: &Value,
    table: &KeycodeTable,
) -> Result<Option<KeyOverrideEntry>, VilDataError> {
    let f = Fields::new(entry)?;
    let (Some(trigger_key), Some(replacement_key)) =
        (f.keycode("triggerKey", table), f.keycode("replacementKey", table))
    else {
        return Ok(None);
    };
    Ok(Some(KeyOverrideEntry {
        trigger_key,
        replacement_key,
        layers: f.word("layers"),
        trigger_mods: f.byte("triggerMods"),
        negative_mods: f.byte("negativeMods"),
        suppressed_mods: f.byte("suppressedMods"),
        options: f.options(0x7f),
        enabled: f.enabled(),
    }))
}

/// As [`tap_dance_entry`].
pub fn alt_repeat_key_entry(
    entry: &Value,
    table: &KeycodeTable,
) -> Result<Option<AltRepeatKeyEntry>, VilDataError> {
    let f = Fields::new(entry)?;
    let (Some(last_key), Some(alt_key)) = (f.keycode("lastKey", table), f.keycode("altKey", table)) else {
        return Ok(None);
    };
    Ok(Some(AltRepeatKeyEntry {
        last_key,
        alt_key,
        allowed_mods: f.byte("allowedMods"),
        options: f.options(0x07),
        enabled: f.enabled(),
    }))
}

/// The values a keyboard holds, as they are, to write them back.
pub fn raw_tap_dance_entry(entry: &Value) -> Result<TapDanceEntry, VilDataError> {
    let f = Fields::new(entry)?;
    Ok(TapDanceEntry {
        on_tap: f.word("onTap"),
        on_hold: f.word("onHold"),
        on_double_tap: f.word("onDoubleTap"),
        on_tap_hold: f.word("onTapHold"),
        tapping_term: f.word("tappingTerm"),
    })
}

/// As [`raw_tap_dance_entry`].
pub fn raw_combo_entry(entry: &Value) -> Result<ComboEntry, VilDataError> {
    let f = Fields::new(entry)?;
    Ok(ComboEntry {
        key1: f.word("key1"),
        key2: f.word("key2"),
        key3: f.word("key3"),
        key4: f.word("key4"),
        output: f.word("output"),
    })
}

/// As [`raw_tap_dance_entry`].
pub fn raw_key_override_entry(entry: &Value) -> Result<KeyOverrideEntry, VilDataError> {
    let f = Fields::new(entry)?;
    Ok(KeyOverrideEntry {
        trigger_key: f.word("triggerKey"),
        replacement_key: f.word("replacementKey"),
        layers: f.word("layers"),
        trigger_mods: f.byte("triggerMods"),
        negative_mods: f.byte("negativeMods"),
        suppressed_mods: f.byte("suppressedMods"),
        options: f.options(0x7f),
        enabled: f.enabled(),
    })
}

/// As [`raw_tap_dance_entry`].
pub fn raw_alt_repeat_key_entry(entry: &Value) -> Result<AltRepeatKeyEntry, VilDataError> {
    let f = Fields::new(entry)?;
    Ok(AltRepeatKeyEntry {
        last_key: f.word("lastKey"),
        alt_key: f.word("altKey"),
        allowed_mods: f.byte("allowedMods"),
        options: f.options(0x07),
        enabled: f.enabled(),
    })
}
