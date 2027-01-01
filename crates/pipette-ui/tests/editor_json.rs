// SPDX-License-Identifier: GPL-2.0-or-later
//! The JSON editors: their text and what typed text writes against the
//! editors of 0.6.x, recorded once (tests/fixtures/editors-json.json), what
//! they keep of an untouched line, and the dialog in headless windows.

mod common;
mod picker_support;

use gpui_kit::prelude::*;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{TestAppContext, Window};
use picker_support::{Fixture, Shown, show, table};
use pipette_keyboard_data::MacroAction;
use pipette_keyboard_data::macros::macro_actions_to_value;
use pipette_ui::editors::json::model::{Held, JsonDocument, JsonError, JsonWrite};
use pipette_ui::editors::json::{JsonDialog, JsonDialogEvent, JsonDialogProps};
use pipette_ui::editors::macros::draft::MacroSet;
use pipette_ui::editors::model::Entry;
use pipette_ui::picker::entries::EntryKind;
use pipette_vial::ComboEntry;
use serde_json::{Value, json};

fn entry(kind: &str, value: &Value) -> Entry {
    let value = value.clone();
    match kind {
        "tapDance" => Entry::TapDance(serde_json::from_value(value).expect("an entry")),
        "combo" => Entry::Combo(serde_json::from_value(value).expect("an entry")),
        "keyOverride" => Entry::KeyOverride(serde_json::from_value(value).expect("an entry")),
        "altRepeatKey" => Entry::AltRepeatKey(serde_json::from_value(value).expect("an entry")),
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

fn kind(name: &str) -> EntryKind {
    match name {
        "macro" => EntryKind::Macro,
        "tapDance" => EntryKind::TapDance,
        "combo" => EntryKind::Combo,
        "keyOverride" => EntryKind::KeyOverride,
        _ => EntryKind::AltRepeatKey,
    }
}

/// The error text the recording holds for `error`.
fn recorded_message(kind: EntryKind, error: &JsonError) -> String {
    match error {
        JsonError::Invalid => "Invalid JSON format".into(),
        JsonError::Entry(index) if kind == EntryKind::Macro => format!("Invalid macro at index {index}"),
        JsonError::Entry(index) => format!("Invalid entry at index {index}"),
        JsonError::UnknownKeycode(name) => format!("Unknown keycode: {name}"),
        JsonError::TappingTerm => "Tapping term must be a number between 0 and 10000".into(),
        other => format!("{other:?}"),
    }
}

fn macros(value: &Value) -> Held {
    let mut set = MacroSet::new(&[], value.as_array().expect("macros").len(), 900, 6);
    for (index, actions) in value.as_array().expect("macros").iter().enumerate() {
        let actions = actions
            .as_array()
            .expect("actions")
            .iter()
            .map(|a| match a["type"].as_str() {
                Some("text") => MacroAction::Text(a["text"].as_str().expect("text").into()),
                Some("delay") => MacroAction::Delay(a["delay"].as_f64().expect("a delay")),
                _ => MacroAction::Tap(
                    a["keycodes"].as_array().expect("codes").iter().filter_map(Value::as_i64).collect(),
                ),
            })
            .collect();
        assert!(set.set(index, actions));
    }
    // As read back from the keyboard.
    let buffer: Vec<f64> = set.write().expect("fits").buffer.iter().map(|&b| f64::from(b)).collect();
    Held::Macros(MacroSet::new(&buffer, set.count(), 900, 6))
}

#[test]
fn text_and_values_are_react_ones() {
    let fixtures: Value = serde_json::from_str(include_str!("fixtures/editors-json.json")).expect("JSON");
    let table = table();
    for fixture in fixtures.as_array().expect("fixtures") {
        let name = fixture["kind"].as_str().expect("a kind");
        let kind = kind(name);
        let held = if kind == EntryKind::Macro {
            macros(&fixture["entries"])
        } else {
            let list = fixture["entries"].as_array().expect("entries");
            Held::Entries(list.iter().map(|e| entry(name, e)).collect())
        };
        let document = JsonDocument::new(kind, &held, &table);
        assert_eq!(document.initial(), fixture["initial"].as_str().expect("text"), "{name}");
        for input in fixture["inputs"].as_array().expect("inputs") {
            let text = input["text"].as_str().expect("text");
            match document.read(text, &held, 6, &table) {
                Err(error) => {
                    assert_eq!(json!(recorded_message(kind, &error)), input["error"], "{name}: {text}");
                }
                Ok(JsonWrite::Entries(changed)) => {
                    let Held::Entries(mut all) = held.clone() else { panic!("entries") };
                    for (index, entry) in changed {
                        all[index] = entry;
                    }
                    let mut expected = input["value"].clone();
                    // A fraction of the tapping term is cut off.
                    for entry in expected.as_array_mut().into_iter().flatten() {
                        if let Some(term) = entry["tappingTerm"].as_f64() {
                            entry["tappingTerm"] = json!(term.trunc() as u64);
                        }
                    }
                    let all: Vec<Value> = all.into_iter().map(written).collect();
                    assert_eq!(json!(all), expected, "{name}: {text}");
                }
                Ok(JsonWrite::Macros(write)) => {
                    let count = fixture["entries"].as_array().expect("macros").len();
                    let buffer: Vec<f64> = write.buffer.iter().map(|&b| f64::from(b)).collect();
                    let set = MacroSet::new(&buffer, count, 900, 6);
                    let made: Vec<Value> = (0..count)
                        .map(|i| {
                            let value = macro_actions_to_value(set.actions(i), &table);
                            serde_json::from_str(&pipette_js_json::stringify(&value)).expect("JSON")
                        })
                        .collect();
                    // Only the first macro is changed by the typed texts.
                    assert_eq!(made[0], json!([["text", "yo"]]), "{name}: {text}");
                }
            }
        }
    }
}

fn combo(key1: u16) -> Entry {
    Entry::Combo(ComboEntry { key1, ..ComboEntry::default() })
}

#[test]
fn an_untouched_line_never_replaces_what_the_keyboard_holds_now() {
    let table = table();
    let opened = Held::Entries(vec![combo(4), combo(5)]);
    let document = JsonDocument::new(EntryKind::Combo, &opened, &table);
    let typed = document.initial().replacen("KC_A", "KC_Z", 1);
    // The second entry changed on the keyboard meanwhile.
    let now = Held::Entries(vec![combo(4), combo(9)]);
    assert_eq!(document.read(&typed, &now, 6, &table), Ok(JsonWrite::Entries(vec![(0, combo(0x1d))])));
}

#[test]
fn a_macro_that_cannot_be_shown_keeps_its_bytes_while_its_line_is_left() {
    let table = table();
    let held = Held::Macros(MacroSet::new(&[1., 9., 0., 97., 0.], 2, 900, 6));
    let document = JsonDocument::new(EntryKind::Macro, &held, &table);
    let typed = document.initial().replacen("\"a\"", "\"b\"", 1);
    let Ok(JsonWrite::Macros(write)) = document.read(&typed, &held, 6, &table) else { panic!("a write") };
    assert_eq!(&write.buffer[..5], [1, 9, 0, b'b', 0]);
    assert_eq!(write.macros, None);
    let edited = document.initial().replacen("[]", "[[\"text\",\"x\"]]", 1);
    assert_eq!(document.read(&edited, &held, 6, &table), Err(JsonError::Locked(0)));
}

#[test]
fn macros_longer_than_the_memory_are_refused_unless_they_are_a_files() {
    let table = table();
    // "ab", its 0 and the 0 of the other macro: 4 bytes.
    for (size, dummy, fits) in [(4, false, true), (3, false, false), (3, true, true)] {
        let mut set = MacroSet::new(&[0., 0.], 2, size, 6);
        if dummy {
            set = set.of_file();
        }
        let held = Held::Macros(set);
        let document = JsonDocument::new(EntryKind::Macro, &held, &table);
        let result = document.read(r#"[[["text","ab"]],[]]"#, &held, 6, &table);
        match result {
            Ok(JsonWrite::Macros(write)) if fits => assert_eq!(&write.buffer[..4], b"ab\0\0"),
            Err(JsonError::TooLarge { used: 4, size: 3 }) if !fits => {}
            other => panic!("size {size}: {other:?}"),
        }
    }
}

type Ui = Fixture<Shown<JsonDialog, JsonDialogEvent>>;

fn props() -> JsonDialogProps {
    JsonDialogProps {
        session: 1,
        kind: EntryKind::Combo,
        held: Held::Entries(vec![combo(4)]),
        table: table(),
        vial_protocol: 6,
        unlocked: false,
    }
}

fn open(cx: &mut TestAppContext) -> Ui {
    show(cx, (1200., 900.), |window: &mut Window, cx| cx.new(|cx| JsonDialog::new(props(), window, cx)))
}

fn replace(cx: &mut TestAppContext, ui: &Ui, text: &str) {
    let view = ui.view(cx);
    ui.with(cx, |window, cx| {
        let input = view.read(cx).input().clone();
        input.update(cx, |input, cx| input.focus(window, cx));
    });
    ui.press(cx, "secondary-a");
    ui.type_text(cx, text);
}

#[gpui_kit::test]
fn typed_text_is_applied_once_it_reads_and_the_keyboard_is_unlocked(cx: &mut TestAppContext) {
    let ui = open(cx);
    replace(cx, &ui, "nonsense");
    assert_eq!(ui.label_of(cx, "json-editor-error").as_deref(), Some("Invalid JSON format"));
    ui.press_id(cx, "json-editor-apply");
    assert_eq!(ui.take(cx), []);
    replace(cx, &ui, r#"[["QK_BOOT","KC_NO","KC_NO","KC_NO","KC_NO"]]"#);
    ui.press_id(cx, "json-editor-apply");
    assert_eq!(ui.take(cx), [JsonDialogEvent::UnlockRequired]);
    ui.change(cx, |dialog, window, cx| {
        dialog.set_props(JsonDialogProps { unlocked: true, ..props() }, window, cx);
    });
    let written = JsonWrite::Entries(vec![(0, combo(0x7c00))]);
    assert_eq!(ui.take(cx), [JsonDialogEvent::Apply(written)]);
}

#[gpui_kit::test]
fn escape_closes_from_the_text_and_export_gives_it(cx: &mut TestAppContext) {
    let ui = open(cx);
    ui.press_id(cx, "json-editor-export");
    let events = ui.take(cx);
    assert!(
        matches!(&events[..], [JsonDialogEvent::Export { name, text }]
            if name == "pipette-fav-combo-current-all" && text.contains("KC_A")),
        "{events:?}"
    );
    replace(cx, &ui, "[]");
    ui.press(cx, "escape");
    assert_eq!(ui.take(cx), [JsonDialogEvent::Close]);
}

/// Export and Cancel have the look of a list's export and import
/// (`px-4 py-2 text-sm`, in the content's colour), not that of a faint
/// secondary button.
#[gpui_kit::test]
fn export_and_cancel_are_full_buttons(cx: &mut TestAppContext) {
    let ui = open(cx);
    for id in ["json-editor-export", "json-editor-cancel"] {
        let height = ui.with(cx, |window, _| window.find(id).bounds().size.height);
        assert_eq!(height, gpui_kit::px(38.), "{id}");
    }
}
