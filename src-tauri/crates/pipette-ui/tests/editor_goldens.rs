// SPDX-License-Identifier: GPL-2.0-or-later
//! The entry dialogs' decisions against what the React dialogs showed and
//! saved (scripts/port-goldens/pipette-ui-editors.ts).

mod common;
mod picker_support;

use picker_support::table;
use pipette_ui::editors::model::{Draft, Entry, SaveStep, read_term};
use pipette_ui::picker::entries::{ALT_REPEAT_KEY_OPTIONS, KEY_OVERRIDE_OPTIONS};
use serde_json::{Value, json};

fn entry(kind: &str, value: &Value) -> Entry {
    let value = value.clone();
    let read = "the recorded entry";
    match kind {
        "tapDance" => Entry::TapDance(serde_json::from_value(value).expect(read)),
        "combo" => Entry::Combo(serde_json::from_value(value).expect(read)),
        "keyOverride" => Entry::KeyOverride(serde_json::from_value(value).expect(read)),
        "altRepeatKey" => Entry::AltRepeatKey(serde_json::from_value(value).expect(read)),
        other => panic!("{other}"),
    }
}

fn written(entry: Entry) -> Value {
    let value = match entry {
        Entry::TapDance(e) => serde_json::to_value(e),
        Entry::Combo(e) => serde_json::to_value(e),
        Entry::KeyOverride(e) => serde_json::to_value(e),
        Entry::AltRepeatKey(e) => serde_json::to_value(e),
    };
    value.expect("an entry is JSON")
}

/// The mask that the text key `name` names.
fn mods(entry: Entry, name: &str) -> u8 {
    match (entry, name) {
        (Entry::KeyOverride(e), "editor.keyOverride.triggerMods") => e.trigger_mods,
        (Entry::KeyOverride(e), "editor.keyOverride.negativeMods") => e.negative_mods,
        (Entry::KeyOverride(e), "editor.keyOverride.suppressedMods") => e.suppressed_mods,
        (Entry::AltRepeatKey(e), "editor.altRepeatKey.allowedMods") => e.allowed_mods,
        _ => panic!("{name}"),
    }
}

#[test]
fn every_step_shows_and_saves_what_react_does() {
    let cases: Value = serde_json::from_str(include_str!("fixtures/editors-entries.json")).expect("JSON");
    let table = table();
    for case in cases.as_array().expect("cases") {
        let name = case["name"].as_str().expect("a name");
        let kind = case["kind"].as_str().expect("a kind");
        let mut draft = Draft::new(entry(kind, &case["entry"]));
        let mut unlocked = case["unlocked"].as_bool().expect("a flag");
        let (mut closes, mut unlocks) = (0, 0);
        let mut term = match draft.entry() {
            Entry::TapDance(e) => Some(e.tapping_term.to_string()),
            _ => None,
        };
        for (at, expected) in case["steps"].as_array().expect("steps").iter().enumerate() {
            let mut saves = Vec::new();
            let mut write = |step: Option<SaveStep>, closes: &mut i32, unlocks: &mut i32| match step {
                Some(SaveStep::Write(entry)) => {
                    saves.push(written(entry));
                    // The Tap Dance dialog's owner closes it.
                    *closes += i32::from(kind != "tapDance");
                }
                Some(SaveStep::Unlock) => *unlocks += 1,
                None => {}
            };
            if let Some(step) = expected["step"].as_array() {
                let text = |i: usize| step[i].as_str().expect("a text");
                let number = |i: usize| step[i].as_u64().expect("a number") as u32;
                match text(0) {
                    "save" => {
                        let step = draft.save(|code| table.is_reset_keycode(code), unlocked);
                        write(step, &mut closes, &mut unlocks);
                    }
                    "unlock" => {
                        unlocked = true;
                        write(draft.unlocked().map(SaveStep::Write), &mut closes, &mut unlocks);
                    }
                    "close" => closes += 1,
                    "clear" => {
                        draft.press_clear();
                    }
                    "revert" => {
                        draft.press_revert();
                    }
                    "enabled" => draft.toggle_enabled(),
                    "term" => {
                        if let Some(read) = read_term(text(1)) {
                            draft.set_tapping_term(read.value);
                            let shown = if read.rewrite || text(1).is_empty() {
                                read.value.to_string()
                            } else {
                                text(1).to_owned()
                            };
                            term = Some(shown);
                        }
                    }
                    "option" => {
                        let names: &[&str] = if kind == "keyOverride" {
                            &KEY_OVERRIDE_OPTIONS
                        } else {
                            &ALT_REPEAT_KEY_OPTIONS
                        };
                        let bit = names.iter().position(|have| *have == text(1)).expect("an option");
                        draft.toggle_option(1 << bit);
                    }
                    "layer" => {
                        let Entry::KeyOverride(e) = draft.entry() else { panic!("{name}") };
                        draft.set_layers(e.layers ^ (1 << number(1)));
                    }
                    "layersAll" => draft.set_layers(0xffff),
                    "layersNone" => draft.set_layers(0),
                    "mods" => {
                        let editor = if kind == "keyOverride" { "keyOverride" } else { "altRepeatKey" };
                        let field = format!("editor.{editor}.{}", text(1));
                        draft.set_mods(&field, mods(draft.entry(), &field) ^ (1 << number(2)));
                    }
                    "pick" => {
                        let code = table.deserialize(&format!("KC_{}", text(2)));
                        draft.set_code(number(1) as usize, u16::try_from(code).expect("a keycode"));
                    }
                    other => panic!("{other}"),
                }
                // Clear and Revert put their entry's term back into the field.
                if let (Entry::TapDance(e), "clear" | "revert") = (draft.entry(), text(0))
                    && !draft.clear.confirming
                    && !draft.revert.confirming
                {
                    term = Some(e.tapping_term.to_string());
                }
            }
            let context = format!("{name}, step {at}: {}", expected["step"]);
            if expected["dirty"].is_boolean() {
                assert_eq!(json!(draft.has_changes()), expected["dirty"], "{context}");
            }
            let enabled =
                draft.entry().enabled().map(|on| json!({ "checked": on, "disabled": !draft.can_enable() }));
            assert_eq!(json!(enabled), expected["enabled"], "{context}");
            assert_eq!(json!(term), expected["term"], "{context}");
            assert_eq!(json!(draft.clear.confirming), expected["clear"], "{context}");
            assert_eq!(json!(draft.revert.confirming), expected["revert"], "{context}");
            // A fraction is cut off when the term is written.
            let mut recorded = expected["saves"].clone();
            for save in recorded.as_array_mut().expect("saves") {
                if let Some(fraction) = save["tappingTerm"].as_f64() {
                    save["tappingTerm"] = json!(fraction.trunc() as u64);
                }
            }
            assert_eq!(json!(saves), recorded, "{context}");
            assert_eq!(json!(closes), expected["closes"], "{context}");
            assert_eq!(json!(unlocks), expected["unlocks"], "{context}");
        }
    }
}

#[test]
fn unsaved_input_is_not_replaced_from_outside() {
    let combo = |key1| Entry::Combo(pipette_vial::ComboEntry { key1, ..Default::default() });
    let mut draft = Draft::new(combo(4));
    // Nothing was typed: the dialog follows.
    assert!(draft.follow(combo(5)));
    assert_eq!(draft.entry(), combo(5));
    assert!(!draft.has_changes());
    // With input, it stays, and Revert now goes to the keyboard's entry.
    draft.set_code(0, 9);
    assert!(!draft.follow(combo(6)));
    assert_eq!(draft.entry(), combo(9));
    assert!(draft.has_changes());
    draft.press_revert();
    draft.press_revert();
    assert_eq!(draft.entry(), combo(6));
    // The entry the dialog's own Save wrote changes nothing on screen.
    draft.set_code(0, 7);
    assert!(!draft.follow(combo(7)));
    assert!(!draft.has_changes());
}
