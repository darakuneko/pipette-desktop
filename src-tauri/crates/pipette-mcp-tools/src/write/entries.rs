// SPDX-License-Identifier: GPL-2.0-or-later
//! `set_combo`, `set_tap_dance`, `set_key_override` and
//! `set_alt_repeat_key`: each replaces one entry, shown before and after as
//! `get_dynamic_entries` shows it. A reset keycode in the new entry needs the
//! keyboard unlocked first.

use pipette_keyboard_data::entries::{
    raw_alt_repeat_key_entry, raw_combo_entry, raw_key_override_entry, raw_tap_dance_entry,
};
use pipette_keycodes::KeycodeTable;
use pipette_session::{DynamicEntry, Keyboard};
use pipette_vial::{AltRepeatKeyEntry, ComboEntry, KeyOverrideEntry, TapDanceEntry};
use serde_json::{Value, json};

use super::{Act, Plan, Planned, summary};
use crate::Result;
use crate::args::{Args, required_bool, required_int, required_int_in};
use crate::keycodes::{alt_repeat_key_view, combo_view, key_override_view, parse_keycode, tap_dance_view};
use crate::ports::{ApprovalRequest, Section, SectionTitle, ValueChange};

const MAX_TAPPING_TERM: i64 = 10000;
const MAX_COMBO_KEYS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Combo,
    TapDance,
    KeyOverride,
    AltRepeatKey,
}

impl Kind {
    fn tool(self) -> &'static str {
        match self {
            Self::Combo => "set_combo",
            Self::TapDance => "set_tap_dance",
            Self::KeyOverride => "set_key_override",
            Self::AltRepeatKey => "set_alt_repeat_key",
        }
    }

    fn title(self) -> SectionTitle {
        match self {
            Self::Combo => SectionTitle::Combo,
            Self::TapDance => SectionTitle::TapDance,
            Self::KeyOverride => SectionTitle::KeyOverride,
            Self::AltRepeatKey => SectionTitle::AltRepeatKey,
        }
    }

    /// The entry kind in error messages.
    fn name(self) -> &'static str {
        match self {
            Self::Combo => "combo",
            Self::TapDance => "tap dance",
            Self::KeyOverride => "key override",
            Self::AltRepeatKey => "alt repeat key",
        }
    }

    fn values(self, keyboard: &Keyboard) -> &[pipette_js_json::Value] {
        let data = &keyboard.data;
        match self {
            Self::Combo => &data.combo_entries,
            Self::TapDance => &data.tap_dance_entries,
            Self::KeyOverride => &data.key_override_entries,
            Self::AltRepeatKey => &data.alt_repeat_key_entries,
        }
    }

    /// How many the firmware has.
    fn count(self, keyboard: &Keyboard) -> usize {
        let counts = keyboard.dynamic_counts;
        usize::from(match self {
            Self::Combo => counts.combo,
            Self::TapDance => counts.tap_dance,
            Self::KeyOverride => counts.key_override,
            Self::AltRepeatKey => counts.alt_repeat_key,
        })
    }

    fn current(self, value: &pipette_js_json::Value) -> Result<DynamicEntry> {
        let entry = match self {
            Self::Combo => raw_combo_entry(value).map(DynamicEntry::Combo),
            Self::TapDance => raw_tap_dance_entry(value).map(DynamicEntry::TapDance),
            Self::KeyOverride => raw_key_override_entry(value).map(DynamicEntry::KeyOverride),
            Self::AltRepeatKey => raw_alt_repeat_key_entry(value).map(DynamicEntry::AltRepeatKey),
        };
        entry.map_err(|e| e.to_string())
    }

    fn parse(self, args: &Args, table: &KeycodeTable) -> Result<DynamicEntry> {
        let code = |name: &str| parse_keycode(args.get(name), table, name);
        let number = |name: &str, max: i64| -> Result<u16> {
            let n = required_int_in(args, name, 0, max)?;
            u16::try_from(n).map_err(|_| format!("{name} is required"))
        };
        let byte = |name: &str, max: i64| -> Result<u8> {
            let n = number(name, max)?;
            u8::try_from(n).map_err(|_| format!("{name} is required"))
        };
        Ok(match self {
            Self::Combo => {
                let keys = args.get("keys").and_then(Value::as_array).filter(|k| k.len() <= MAX_COMBO_KEYS);
                let keys =
                    keys.ok_or_else(|| format!("keys must be a list of at most {MAX_COMBO_KEYS} QMK ids"))?;
                let mut codes = keys
                    .iter()
                    .enumerate()
                    .map(|(i, id)| parse_keycode(Some(id), table, &format!("keys[{i}]")))
                    .collect::<Result<Vec<u16>>>()?;
                // The firmware reads KC_NO as an unused slot.
                if codes.contains(&0) {
                    return Err("keys cannot hold KC_NO; list only the keys of the combo".into());
                }
                codes.resize(MAX_COMBO_KEYS, 0);
                DynamicEntry::Combo(ComboEntry {
                    key1: codes[0],
                    key2: codes[1],
                    key3: codes[2],
                    key4: codes[3],
                    output: code("output")?,
                })
            }
            Self::TapDance => DynamicEntry::TapDance(TapDanceEntry {
                on_tap: code("on_tap")?,
                on_hold: code("on_hold")?,
                on_double_tap: code("on_double_tap")?,
                on_tap_hold: code("on_tap_hold")?,
                tapping_term: number("tapping_term", MAX_TAPPING_TERM)?,
            }),
            Self::KeyOverride => DynamicEntry::KeyOverride(KeyOverrideEntry {
                trigger_key: code("trigger_key")?,
                replacement_key: code("replacement_key")?,
                layers: number("layers", 0xffff)?,
                trigger_mods: byte("trigger_mods", 0xff)?,
                negative_mods: byte("negative_mods", 0xff)?,
                suppressed_mods: byte("suppressed_mods", 0xff)?,
                // The firmware keeps six option bits.
                options: byte("options", 0x3f)?,
                enabled: required_bool(args, "enabled")?,
            }),
            Self::AltRepeatKey => DynamicEntry::AltRepeatKey(AltRepeatKeyEntry {
                last_key: code("last_key")?,
                alt_key: code("alt_key")?,
                allowed_mods: byte("allowed_mods", 0xff)?,
                // The firmware keeps three option bits.
                options: byte("options", 0x07)?,
                enabled: required_bool(args, "enabled")?,
            }),
        })
    }
}

fn view(entry: &DynamicEntry, table: &KeycodeTable) -> Value {
    match entry {
        DynamicEntry::Combo(e) => combo_view(e, table),
        DynamicEntry::TapDance(e) => tap_dance_view(e, table),
        DynamicEntry::KeyOverride(e) => key_override_view(e, table),
        DynamicEntry::AltRepeatKey(e) => alt_repeat_key_view(e, table),
    }
}

fn keycodes(entry: &DynamicEntry) -> Vec<u16> {
    match entry {
        DynamicEntry::Combo(e) => vec![e.key1, e.key2, e.key3, e.key4, e.output],
        DynamicEntry::TapDance(e) => vec![e.on_tap, e.on_hold, e.on_double_tap, e.on_tap_hold],
        DynamicEntry::KeyOverride(e) => vec![e.trigger_key, e.replacement_key],
        DynamicEntry::AltRepeatKey(e) => vec![e.last_key, e.alt_key],
    }
}

pub(crate) fn set_entry(kind: Kind, args: &Args, keyboard: &Keyboard) -> Result<Plan> {
    let available = kind.count(keyboard).min(kind.values(keyboard).len());
    if available == 0 {
        return Err(format!("this keyboard has no {} entries", kind.name()));
    }
    let index = required_int(args, "index", i64::try_from(available).unwrap_or(i64::MAX))?;
    let index = usize::try_from(index).map_err(|_| "index is required".to_owned())?;
    let table = &keyboard.table;
    let next = kind.parse(args, table)?;
    let current = kind.current(&kind.values(keyboard)[index])?;
    let shown = view(&current, table).to_string();
    let after = view(&next, table).to_string();
    let (before, seen) = Planned(keyboard)
        .before(move |k| kind.values(k).get(index).map(pipette_js_json::stringify).unwrap_or_default());
    let changed = shown != after;
    let change = ValueChange { label: index.to_string(), before: shown, after };
    Ok(Plan {
        has_changes: changed,
        request: ApprovalRequest {
            tool: kind.tool(),
            keys: None,
            sections: Some(vec![Section { title: kind.title(), changes: vec![change] }]),
            backup: true,
            caution: None,
        },
        before,
        seen,
        unlock: keycodes(&next).into_iter().any(|c| table.is_reset_keycode(c)),
        summary: summary(json!({ "index": index, "entry": view(&next, table) })),
        act: Act::Entry { index, entry: next },
    })
}
