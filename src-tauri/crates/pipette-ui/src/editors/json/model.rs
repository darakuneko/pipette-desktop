// SPDX-License-Identifier: GPL-2.0-or-later
//! The JSON of all entries of a kind (TapDanceJsonEditor.tsx,
//! json-entry-serializers.ts, useKeymapJsonEditors.ts): the text the editor
//! opens with, and what typed text writes.
//!
//! Only what the user changed in the text is read and written, so that an
//! untouched line never replaces what the keyboard holds by now, and a macro
//! holding what cannot be shown stays as it is while its line is left alone.

use pipette_js_json::{Object, Value, stringify_with_gap};
use pipette_keyboard_data::macros::macro_actions_to_value;
use pipette_keycodes::KeycodeTable;
use pipette_vial::{AltRepeatKeyEntry, ComboEntry, KeyOverrideEntry, TapDanceEntry};

use crate::editors::keycode_names::is_valid_keycode;
use crate::editors::macros::draft::{MacroSet, MacroWrite};
use crate::editors::macros::json::{Refusal, actions_of};
use crate::editors::model::Entry;
use crate::picker::entries::EntryKind;

/// Everything of one kind, as the keyboard holds it.
#[derive(Clone, Debug)]
pub enum Held {
    Entries(Vec<Entry>),
    Macros(MacroSet),
}

/// Why typed text is not taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JsonError {
    /// It does not read as the JSON of this many entries.
    Invalid,
    /// The entry at an index has another shape.
    Entry(usize),
    UnknownKeycode(String),
    TappingTerm,
    /// The macro at an index holds what cannot be shown: its line stays.
    Locked(usize),
    /// The macros take more bytes than the keyboard has.
    TooLarge {
        used: usize,
        size: usize,
    },
}

/// What typed text writes.
#[derive(Clone, Debug, PartialEq)]
pub enum JsonWrite {
    /// The entries that differ from what the keyboard holds, by index.
    Entries(Vec<(usize, Entry)>),
    Macros(MacroWrite),
}

impl JsonWrite {
    /// The keycodes the write depends on: saving one that resets the keyboard
    /// needs an unlocked keyboard.
    pub fn codes(&self, held: &Held) -> Vec<u16> {
        let (Self::Entries(changed), Held::Entries(held)) = (self, held) else { return Vec::new() };
        // Every entry of the text is applied, changed or not.
        let changed_at = |at: usize| changed.iter().find(|(index, _)| *index == at).map(|(_, e)| *e);
        held.iter().enumerate().flat_map(|(at, entry)| changed_at(at).unwrap_or(*entry).codes()).collect()
    }
}

fn name(table: &KeycodeTable, code: u16) -> Value {
    table.serialize(i64::from(code)).into()
}

fn entry_value(entry: Entry, table: &KeycodeTable) -> Value {
    let object = |fields: Vec<(&str, Value)>| {
        let mut object = Object::default();
        for (key, value) in fields {
            object.insert(key, value);
        }
        Value::Object(object)
    };
    let number = |n: u16| Value::from(f64::from(n));
    let byte = |n: u8| Value::from(f64::from(n));
    match entry {
        Entry::TapDance(e) => Value::Array(vec![
            name(table, e.on_tap),
            name(table, e.on_hold),
            name(table, e.on_double_tap),
            name(table, e.on_tap_hold),
            number(e.tapping_term),
        ]),
        Entry::Combo(e) => {
            Value::Array([e.key1, e.key2, e.key3, e.key4, e.output].map(|c| name(table, c)).to_vec())
        }
        Entry::KeyOverride(e) => object(vec![
            ("triggerKey", name(table, e.trigger_key)),
            ("replacementKey", name(table, e.replacement_key)),
            ("layers", number(e.layers)),
            ("triggerMods", byte(e.trigger_mods)),
            ("negativeMods", byte(e.negative_mods)),
            ("suppressedMods", byte(e.suppressed_mods)),
            ("options", byte(e.options)),
            ("enabled", Value::Bool(e.enabled)),
        ]),
        Entry::AltRepeatKey(e) => object(vec![
            ("lastKey", name(table, e.last_key)),
            ("altKey", name(table, e.alt_key)),
            ("allowedMods", byte(e.allowed_mods)),
            ("options", byte(e.options)),
            ("enabled", Value::Bool(e.enabled)),
        ]),
    }
}

impl Held {
    fn items(&self, table: &KeycodeTable) -> Vec<Value> {
        match self {
            Self::Entries(entries) => entries.iter().map(|e| entry_value(*e, table)).collect(),
            Self::Macros(macros) => {
                (0..macros.count()).map(|i| macro_actions_to_value(macros.actions(i), table)).collect()
            }
        }
    }
}

/// A whole number from 0 to `max`.
fn whole(value: Option<&Value>, max: u32) -> Option<u32> {
    match value {
        Some(Value::Number(n)) if n.fract() == 0. && *n >= 0. && *n <= f64::from(max) => Some(*n as u32),
        _ => None,
    }
}

/// The keycode named by `value`, which `shape` refuses when it is no text.
fn keycode(value: Option<&Value>, shape: &JsonError, table: &KeycodeTable) -> Result<u16, JsonError> {
    let Some(Value::String(name)) = value else { return Err(shape.clone()) };
    let name = name.to_string_lossy();
    is_valid_keycode(&name, table)
        .then(|| u16::try_from(table.deserialize(&name)).ok())
        .flatten()
        .ok_or_else(|| JsonError::UnknownKeycode(name.into_owned()))
}

fn parse_entry(
    kind: EntryKind,
    index: usize,
    value: &Value,
    table: &KeycodeTable,
) -> Result<Entry, JsonError> {
    let shape = JsonError::Entry(index);
    let fail = || shape.clone();
    let key = |v: Option<&Value>| keycode(v, &shape, table);
    Ok(match kind {
        EntryKind::TapDance => {
            // A Tap Dance line of another shape reads as bad JSON.
            let shape = JsonError::Invalid;
            let Value::Array(parts) = value else { return Err(shape) };
            let [a, b, c, d, term] = parts.as_slice() else { return Err(shape) };
            let term = match term {
                Value::Number(n) if (0. ..=10_000.).contains(n) => *n as u16,
                _ => return Err(JsonError::TappingTerm),
            };
            let key = |v| keycode(Some(v), &shape, table);
            Entry::TapDance(TapDanceEntry {
                on_tap: key(a)?,
                on_hold: key(b)?,
                on_double_tap: key(c)?,
                on_tap_hold: key(d)?,
                tapping_term: term,
            })
        }
        EntryKind::Combo => {
            let Value::Array(parts) = value else { return Err(fail()) };
            let [a, b, c, d, e] = parts.as_slice() else { return Err(fail()) };
            Entry::Combo(ComboEntry {
                key1: key(Some(a))?,
                key2: key(Some(b))?,
                key3: key(Some(c))?,
                key4: key(Some(d))?,
                output: key(Some(e))?,
            })
        }
        EntryKind::KeyOverride | EntryKind::AltRepeatKey => {
            let Value::Object(object) = value else { return Err(fail()) };
            let flag = |name: &str| match object.get(name) {
                Some(Value::Bool(flag)) => Ok(*flag),
                _ => Err(fail()),
            };
            let number = |name: &str, max: u32| whole(object.get(name), max).ok_or_else(fail);
            if kind == EntryKind::KeyOverride {
                Entry::KeyOverride(KeyOverrideEntry {
                    trigger_key: key(object.get("triggerKey"))?,
                    replacement_key: key(object.get("replacementKey"))?,
                    layers: number("layers", 0xffff)? as u16,
                    trigger_mods: number("triggerMods", 0xff)? as u8,
                    negative_mods: number("negativeMods", 0xff)? as u8,
                    suppressed_mods: number("suppressedMods", 0xff)? as u8,
                    options: number("options", 0x7f)? as u8,
                    enabled: flag("enabled")?,
                })
            } else {
                Entry::AltRepeatKey(AltRepeatKeyEntry {
                    last_key: key(object.get("lastKey"))?,
                    alt_key: key(object.get("altKey"))?,
                    allowed_mods: number("allowedMods", 0xff)? as u8,
                    options: number("options", 7)? as u8,
                    enabled: flag("enabled")?,
                })
            }
        }
        EntryKind::Macro => return Err(JsonError::Invalid),
    })
}

/// The text of one editor: what it opened with and how it reads.
#[derive(Clone, Debug)]
pub struct JsonDocument {
    kind: EntryKind,
    /// The lines of the text the editor opened with, one an entry.
    base: Vec<Value>,
}

impl JsonDocument {
    pub fn new(kind: EntryKind, held: &Held, table: &KeycodeTable) -> Self {
        Self { kind, base: held.items(table) }
    }

    pub fn kind(&self) -> EntryKind {
        self.kind
    }

    /// The text the editor opens with.
    pub fn initial(&self) -> String {
        stringify_with_gap(&Value::Array(self.base.clone()), "  ")
    }

    /// What `text` writes over `held`.
    pub fn read(
        &self,
        text: &str,
        held: &Held,
        vial_protocol: i32,
        table: &KeycodeTable,
    ) -> Result<JsonWrite, JsonError> {
        let Ok(Value::Array(items)) = pipette_js_json::parse(text) else {
            return Err(JsonError::Invalid);
        };
        if items.len() != self.base.len() {
            return Err(JsonError::Invalid);
        }
        let changed = items.iter().zip(&self.base).enumerate().filter(|(_, (item, base))| item != base);
        match held {
            Held::Entries(entries) => {
                let mut written = Vec::new();
                for (index, (item, _)) in changed {
                    let entry = parse_entry(self.kind, index, item, table)?;
                    if entries.get(index).is_some_and(|held| *held != entry) {
                        written.push((index, entry));
                    }
                }
                Ok(JsonWrite::Entries(written))
            }
            Held::Macros(macros) => {
                let mut macros = macros.clone();
                for (index, (item, _)) in changed {
                    let actions =
                        actions_of(item, vial_protocol, table).map_err(|refusal| match refusal {
                            Refusal::Invalid => JsonError::Entry(index),
                            Refusal::UnknownKeycode(name) => JsonError::UnknownKeycode(name),
                        })?;
                    let taken =
                        if actions.is_empty() { macros.clear(index) } else { macros.set(index, actions) };
                    if !taken {
                        return Err(JsonError::Locked(index));
                    }
                }
                macros
                    .write()
                    .map(JsonWrite::Macros)
                    .ok_or(JsonError::TooLarge { used: macros.memory_used(), size: macros.memory_size() })
            }
        }
    }
}
