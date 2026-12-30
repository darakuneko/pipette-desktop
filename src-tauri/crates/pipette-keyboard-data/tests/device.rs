// SPDX-License-Identifier: GPL-2.0-or-later
// Applying files to the virtual keyboard: what it holds afterwards is what the
// plan says, and a failure at any report is undone by the rollback. No real
// device is reached.

#![allow(clippy::unwrap_used)]

mod common;
#[path = "common/recorder.rs"]
mod recorder;

use std::cell::Cell;
use std::ffi::CString;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use common::*;
use pipette_hid::{HidBackend, HidHandle, HidService, RawDeviceInfo, Timing, VirtualDeviceMode};
use pipette_js_json::Value;
use pipette_keyboard_data::{
    ApplyError, ApplyPlan, DeviceWrite, KeyboardData, Place, SkipReason, Skipped, VilFile, needs_unlock,
    plan_apply_vil_file,
};
use pipette_keycodes::KeycodeTable;
use pipette_layout::{KeyboardDefinition, parse_definition_layout};
use pipette_vial::{
    Definition, Geometry, HidError, LoadedKeyboard, Protocol, ProtocolError, Report, TapDanceEntry,
    Transport, load_keyboard,
};

struct NoHardware;

impl HidBackend for NoHardware {
    fn enumerate(&self) -> Result<Vec<RawDeviceInfo>, HidError> {
        Ok(Vec::new())
    }

    fn open_path(&self, _path: &CString) -> Result<Arc<dyn HidHandle>, HidError> {
        Err(HidError::NotOpen)
    }
}

/// The virtual keyboard, with one report that can fail before or after it
/// reaches the keyboard.
struct Faulty {
    service: HidService,
    clock: Arc<AtomicU64>,
    sent: Cell<usize>,
    fail_at: Cell<usize>,
    deliver: Cell<bool>,
}

impl Transport for Faulty {
    fn send_receive(&self, data: &[u8]) -> Result<Report, HidError> {
        let number = self.sent.get();
        self.sent.set(number + 1);
        if number == self.fail_at.get() {
            if self.deliver.get() {
                self.service.send_receive(data)?;
            }
            return Err(HidError::ReadTimeout);
        }
        self.service.send_receive(data)
    }
}

type Keyboard = Protocol<Faulty>;

fn keyboard() -> Keyboard {
    let clock = Arc::new(AtomicU64::new(1_000));
    let now = Arc::clone(&clock);
    let timing = Timing::new(move || now.load(Ordering::SeqCst), |_| {});
    let service = HidService::with_backend(Box::new(NoHardware), VirtualDeviceMode::Only, timing);
    let device = &service.list_devices().unwrap()[0];
    assert!(service.open_device(device.vendor_id, device.product_id).unwrap());
    let faulty = Faulty {
        service,
        clock,
        sent: Cell::new(0),
        fail_at: Cell::new(usize::MAX),
        deliver: Cell::new(false),
    };
    Protocol::with_sleeper(faulty, |_| {})
}

fn unlock(keyboard: &Keyboard) {
    let transport = keyboard.transport();
    let controller = transport.service.virtual_device();
    controller.set_unlock_counter_max(1);
    controller.hold_keys(&[(0, 0), (0, 1)]);
    keyboard.unlock_start().unwrap();
    transport.clock.fetch_add(200, Ordering::SeqCst);
    keyboard.unlock_poll().unwrap();
    controller.release_all();
    assert!(controller.get_state().unlocked);
}

fn geometry(definition: &Definition) -> Result<Geometry, String> {
    let parsed = KeyboardDefinition::from_value(definition.value.clone());
    let layout = parse_definition_layout(&parsed).map_err(|e| e.to_string())?;
    Ok(Geometry {
        rows: parsed.rows().unwrap_or_default() as u32,
        cols: parsed.cols().unwrap_or_default() as u32,
        encoder_count: layout.encoder_count,
    })
}

fn load(keyboard: &Keyboard) -> LoadedKeyboard {
    load_keyboard(keyboard, &geometry, &mut |_| {}).unwrap()
}

fn read(keyboard: &Keyboard) -> KeyboardData {
    KeyboardData::from(&load(keyboard))
}

fn table_of(data: &KeyboardData, protocol: i32) -> KeycodeTable {
    keyboard_table(protocol, data.definition.as_ref().unwrap(), data.layers)
}

fn run(keyboard: &Keyboard, writes: &[DeviceWrite]) -> Result<(), ProtocolError> {
    writes.iter().try_for_each(|w| recorder::write(keyboard, w))
}

/// What the keyboard holds, without the unlock state.
fn assert_holds(keyboard: &Keyboard, expected: &KeyboardData, context: &str) {
    let mut held = read(keyboard);
    // Names are the app's, not the keyboard's.
    held.layer_names.clone_from(&expected.layer_names);
    held.unlocked = expected.unlocked;
    held.vial_protocol = expected.vial_protocol;
    assert_same(&state_value(&held), &state_value(expected), context);
}

/// Fails every report of `plan` in turn, before and after it reaches the
/// keyboard, and rolls back.
fn fail_every_report(keyboard: &Keyboard, plan: &ApplyPlan, before: &KeyboardData) {
    let transport = keyboard.transport();
    transport.sent.set(0);
    run(keyboard, &plan.writes).unwrap();
    let total = transport.sent.get();
    run(keyboard, &plan.rollback).unwrap();
    assert_holds(keyboard, before, "rollback of a whole apply");
    assert!(total > 100);
    for deliver in [false, true] {
        for report in 0..total {
            transport.sent.set(0);
            transport.fail_at.set(report);
            transport.deliver.set(deliver);
            assert!(run(keyboard, &plan.writes).is_err());
            transport.fail_at.set(usize::MAX);
            run(keyboard, &plan.rollback).unwrap();
            assert_holds(keyboard, before, &format!("report {report} delivered {deliver}"));
        }
    }
}

fn parse(json: &str) -> Value {
    pipette_js_json::parse(json).unwrap()
}

/// The keyboard's own file with every part changed.
fn edited(data: &KeyboardData, table: &KeycodeTable) -> VilFile {
    let mut file = data.serialize(table);
    let keymap = file.get("keymap").unwrap().as_object().unwrap().iter().enumerate();
    let keymap =
        keymap.map(|(i, (key, _))| (key.clone(), Value::Number(f64::from(4 + (i % 30) as u32)))).collect();
    file.set("keymap", Value::Object(keymap));
    file.set("layoutOptions", Value::Number(3.0));
    file.set("macros", numbers(&[1.0, 1.0, 5.0, 0.0, 104.0, 105.0, 0.0]));
    file.set("macroJson", Value::Null);
    let tap_dance = parse(r#"{"onTap":4,"onHold":5,"onDoubleTap":6,"onTapHold":7,"tappingTerm":150}"#);
    file.set("tapDance", Value::Array(vec![tap_dance; 32]));
    let combo = parse(r#"{"key1":4,"key2":5,"key3":0,"key4":0,"output":7}"#);
    file.set("combo", Value::Array(vec![combo; 32]));
    let key_override = parse(
        r#"{"triggerKey":4,"replacementKey":5,"layers":3,"triggerMods":1,"negativeMods":2,
            "suppressedMods":3,"options":5,"enabled":true}"#,
    );
    file.set("keyOverride", Value::Array(vec![key_override; 32]));
    let alt_repeat = parse(r#"{"lastKey":4,"altKey":5,"allowedMods":2,"options":3,"enabled":true}"#);
    file.set("altRepeatKey", Value::Array(vec![alt_repeat; 32]));
    let settings = file.get("qmkSettings").unwrap().as_object().unwrap().iter();
    let settings = settings
        .map(|(qsid, data)| {
            let bytes = (0..list(data).len()).map(|i| Value::Number(if i == 0 { 1.0 } else { 0.0 }));
            (qsid.clone(), Value::Array(bytes.collect()))
        })
        .collect();
    file.set("qmkSettings", Value::Object(settings));
    file
}

/// A file of the same keyboard with less in it: two layers, no entries, one
/// setting and one macro missing.
fn smaller(data: &KeyboardData, table: &KeycodeTable) -> VilFile {
    let mut file = edited(data, table);
    let of = |key: &str| file.get(key).unwrap().as_object().unwrap().clone();
    let keymap = of("keymap")
        .iter()
        .filter(|(key, _)| key.to_string_lossy().starts_with(['0', '1']))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let mut settings = of("qmkSettings");
    settings.remove("7");
    file.set("keymap", Value::Object(keymap));
    file.set("qmkSettings", Value::Object(settings));
    for key in ["tapDance", "combo", "keyOverride", "altRepeatKey"] {
        file.set(key, Value::Array(Vec::new()));
    }
    file.set("macros", numbers(&[120.0, 0.0]));
    file
}

#[test]
fn the_keyboard_holds_the_planned_state_and_every_failure_is_undone() {
    let keyboard = keyboard();
    unlock(&keyboard);
    let before = read(&keyboard);
    let table = table_of(&before, 6);
    let plan = plan_apply_vil_file(&edited(&before, &table).into(), &before, &table).unwrap();
    assert!(plan.skipped.is_empty(), "{:?}", plan.skipped);
    run(&keyboard, &plan.writes).unwrap();
    assert_holds(&keyboard, &plan.state, "applied");
    run(&keyboard, &plan.rollback).unwrap();
    assert_holds(&keyboard, &before, "rolled back");
    fail_every_report(&keyboard, &plan, &before);
}

#[test]
fn a_smaller_file_keeps_the_rest_and_what_follows_it_can_be_undone() {
    let keyboard = keyboard();
    unlock(&keyboard);
    let before = read(&keyboard);
    let table = table_of(&before, 6);
    let small = plan_apply_vil_file(&smaller(&before, &table).into(), &before, &table).unwrap();
    assert!(small.skipped.is_empty(), "{:?}", small.skipped);
    run(&keyboard, &small.writes).unwrap();
    assert_holds(&keyboard, &small.state, "the smaller file");
    let held = read(&keyboard);
    assert_eq!(held.keymap.get("3,0,0"), before.keymap.get("3,0,0"));
    assert_eq!(held.tap_dance_entries, before.tap_dance_entries);
    assert_eq!(held.qmk_settings_values.get("7"), before.qmk_settings_values.get("7"));
    // The file has one macro: the others are empty.
    assert_eq!(held.macro_buffer[..3], [120.0, 0.0, 0.0]);

    let full = plan_apply_vil_file(&edited(&before, &table).into(), &small.state, &table).unwrap();
    fail_every_report(&keyboard, &full, &held);
}

#[test]
fn a_rollback_writes_back_numbers_the_protocol_has_no_key_for() {
    let keyboard = keyboard();
    unlock(&keyboard);
    // Stand-ins of protocol 5 tables, as a keyboard can hold them.
    keyboard.set_keycode(0, 0, 0, 0x9991).unwrap();
    let entry = TapDanceEntry { on_tap: 4, on_hold: 0x999e, tapping_term: 200, ..Default::default() };
    keyboard.set_tap_dance(1, &entry).unwrap();
    let mut before = read(&keyboard);
    before.vial_protocol = 5.0;
    let table = table_of(&before, 5);
    let plan = plan_apply_vil_file(&edited(&before, &table).into(), &before, &table).unwrap();
    run(&keyboard, &plan.writes).unwrap();
    run(&keyboard, &plan.rollback).unwrap();
    assert_holds(&keyboard, &before, "rolled back");
}

#[test]
fn macros_that_do_not_fit_refuse_the_apply() {
    let keyboard = keyboard();
    let before = read(&keyboard);
    let table = table_of(&before, 6);
    let mut file = before.serialize(&table);
    // 899 characters fit with their 0; 900 do not.
    file.set("macroJson", Value::Null);
    for (length, fits) in [(899, true), (900, false)] {
        let mut macros = vec![97.0; length];
        macros.push(0.0);
        file.set("macros", numbers(&macros));
        let plan = plan_apply_vil_file(&file.clone().into(), &before, &table);
        match plan {
            Ok(plan) => assert!(fits && plan.state.macro_buffer.len() == 900),
            Err(error) => {
                assert!(!fits);
                assert!(matches!(error, ApplyError::MacrosTooLong { needed: 901, size: 900 }));
            }
        }
    }
}

#[test]
fn an_unread_unlock_status_is_not_taken_as_unlocked() {
    let keyboard = keyboard();
    let mut loaded = load(&keyboard);
    // Locked, as the virtual keyboard starts.
    let locked = KeyboardData::from(&loaded);
    assert_eq!(locked.unlocked, Some(false));
    assert!(needs_unlock(&locked));
    loaded.unlock_status = None;
    let unread = KeyboardData::from(&loaded);
    assert_eq!(unread.unlocked, None);
    assert!(needs_unlock(&unread));
    unlock(&keyboard);
    assert!(!needs_unlock(&read(&keyboard)));
    let mut dummy = locked;
    dummy.is_dummy = true;
    assert!(!needs_unlock(&dummy));
}

#[test]
fn a_setting_that_was_not_read_is_not_written() {
    let keyboard = keyboard();
    unlock(&keyboard);
    let held = read(&keyboard);
    let table = table_of(&held, 6);
    let mut unread = load(&keyboard);
    unread.qmk_settings_values.clear();
    let unread = KeyboardData::from(&unread);
    let plan = plan_apply_vil_file(&edited(&held, &table).into(), &unread, &table).unwrap();
    assert_eq!(plan.skipped.len(), held.supported_qsids.len());
    assert!(plan.writes.iter().all(|w| !matches!(w, DeviceWrite::QmkSetting { .. })));
    run(&keyboard, &plan.writes).unwrap();
    run(&keyboard, &plan.rollback).unwrap();
    assert_holds(&keyboard, &held, "rolled back");
}

#[test]
fn a_keyboard_with_a_full_macro_buffer_restores_the_rest_of_its_own_snapshot() {
    let keyboard = keyboard();
    unlock(&keyboard);
    // One macro, then one that runs to the last byte with no 0.
    let mut full = b"one\0".to_vec();
    full.resize(900, b'x');
    keyboard.set_macro_buffer(&full).unwrap();
    let held = read(&keyboard);
    let table = table_of(&held, 6);
    let snapshot = held.serialize(&table);
    keyboard.set_keycode(0, 0, 0, 5).unwrap();
    let changed = read(&keyboard);

    let plan = plan_apply_vil_file(&snapshot.clone().into(), &changed, &table).unwrap();
    assert_eq!(plan.skipped, [Skipped::new(Place::MacroBuffer, SkipReason::Unterminated)]);
    assert!(plan.writes.iter().all(|w| !matches!(w, DeviceWrite::MacroBuffer(_))));
    run(&keyboard, &plan.writes).unwrap();
    assert_holds(&keyboard, &plan.state, "restored");
    assert_eq!(read(&keyboard).keymap, held.keymap);
    assert_eq!(read(&keyboard).macro_buffer, held.macro_buffer);

    // A buffer longer than the keyboard's is refused, with or without its 0.
    for macros in [vec![97.0; 901], [vec![97.0; 900], vec![0.0]].concat()] {
        let mut longer = snapshot.clone();
        longer.set("macroJson", Value::Null);
        longer.set("macros", numbers(&macros));
        let refused = plan_apply_vil_file(&longer.into(), &changed, &table);
        assert!(matches!(refused, Err(ApplyError::MacrosTooLong { .. })), "{refused:?}");
    }
}
