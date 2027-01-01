// SPDX-License-Identifier: GPL-2.0-or-later
// The pure decisions against what the renderer's hooks and functions did
// (scripts/port-goldens/pipette-session.ts).

#![allow(clippy::unwrap_used)]

mod common;

use std::collections::HashMap;
use std::ffi::CString;

use common::FakeApp;
use indexmap::IndexMap;
use pipette_hid::{DeviceInfo, DeviceType};
use pipette_js_json::{Object, Value, parse};
use pipette_keycodes::{KeycodeTable, KeymapRewriteTable, build_keymap_rewrite_table};
use pipette_layout::{MatrixPos, parse_kle};
use pipette_session::*;

fn golden(name: &str) -> Vec<Object> {
    let all = parse(include_str!("fixtures/session.json")).unwrap();
    array(all.as_object().unwrap().get(name).unwrap()).iter().map(object).collect()
}

fn array(value: &Value) -> Vec<Value> {
    match value {
        Value::Array(items) => items.clone(),
        other => panic!("not an array: {other:?}"),
    }
}

fn object(value: &Value) -> Object {
    value.as_object().unwrap().clone()
}

fn field<'a>(object: &'a Object, name: &str) -> &'a Value {
    object.get(name).unwrap_or_else(|| panic!("no {name}"))
}

fn optional<'a>(object: &'a Object, name: &str) -> Option<&'a Value> {
    object.get(name).filter(|v| **v != Value::Null)
}

fn number(value: &Value) -> f64 {
    match value {
        Value::Number(n) => *n,
        other => panic!("not a number: {other:?}"),
    }
}

fn int(object: &Object, name: &str) -> i64 {
    number(field(object, name)) as i64
}

fn byte(object: &Object, name: &str) -> u8 {
    u8::try_from(int(object, name)).unwrap()
}

fn flag(object: &Object, name: &str) -> bool {
    matches!(field(object, name), Value::Bool(true))
}

fn text(object: &Object, name: &str) -> String {
    field(object, name).as_str().unwrap().to_owned()
}

fn id(entry: Option<&std::sync::Arc<Entry>>) -> Option<i64> {
    entry.map(|e| i64::try_from(e.id).unwrap())
}

#[test]
fn the_history_moves_as_the_hook_does() {
    let change = Change { layer: 0, slot: Slot::Key { row: 0, col: 0 }, old: 1, new: 2, mask_part: None };
    let cases = golden("histories");
    assert!(cases.len() >= 5);
    for case in cases {
        let mut history = History::new(int(&case, "max") as usize);
        for (i, step) in array(field(&case, "steps")).iter().map(object).enumerate() {
            let tag = || u64::try_from(int(&step, "tag")).unwrap();
            let moved = match text(&step, "op").as_str() {
                "push" => {
                    history.push(Step::Single(change));
                    None
                }
                "undo" => Some(history.undo(tag())),
                "redo" => Some(history.redo(tag())),
                "max" => {
                    history.set_max(int(&step, "max") as usize);
                    None
                }
                _ => {
                    history.clear();
                    None
                }
            };
            assert_eq!(moved, optional(&step, "moved").map(|v| *v == Value::Bool(true)), "{case:?} {i}");
            let tops = [Direction::Undo, Direction::Redo].map(|d| id(history.top(d)));
            let expected = ["undoTop", "redoTop"].map(|n| optional(&step, n).map(|v| number(v) as i64));
            assert_eq!(tops, expected, "{case:?} {i}");
        }
    }
}

fn slot_of(entry: &Object) -> Slot {
    if text(entry, "kind") == "key" {
        Slot::Key { row: byte(entry, "row"), col: byte(entry, "col") }
    } else {
        Slot::Encoder { index: byte(entry, "idx"), direction: byte(entry, "dir") }
    }
}

fn change_of(entry: &Object) -> Change {
    Change {
        layer: byte(entry, "layer"),
        slot: slot_of(entry),
        old: int(entry, "oldKeycode"),
        new: int(entry, "newKeycode"),
        mask_part: None,
    }
}

fn step_of(entry: &Object) -> Step {
    if text(entry, "kind") == "batch" {
        Step::Batch(array(field(entry, "entries")).iter().map(|e| change_of(&object(e))).collect())
    } else {
        Step::Single(change_of(entry))
    }
}

#[test]
fn the_popover_keycodes_match() {
    let cases = golden("popovers");
    assert!(cases.len() >= 40);
    for case in cases {
        let top = optional(&case, "top").map(|t| Entry { id: 1, step: step_of(&object(t)) });
        let slot = slot_of(&object(field(&case, "place")));
        let at = |direction| keycode_at_place(top.as_ref(), byte(&case, "layer"), Some(slot), direction);
        let expected = |name| optional(&case, name).map(|v| number(v) as i64);
        assert_eq!(at(Direction::Undo), expected("undo"), "{case:?}");
        assert_eq!(at(Direction::Redo), expected("redo"), "{case:?}");
    }
}

#[test]
fn a_batch_is_written_in_the_same_order() {
    let cases = golden("batches");
    assert!(cases.len() >= 8);
    for case in cases {
        let changes = array(field(&case, "entries")).iter().map(|e| change_of(&object(e))).collect();
        let direction = if flag(&case, "undo") { Direction::Undo } else { Direction::Redo };
        let reset: Vec<i64> = array(field(&case, "resetCodes")).iter().map(|c| number(c) as i64).collect();
        let ordered = changes_in_order(&Step::Batch(changes), direction);
        let order = order_batch(&ordered, direction, |code| reset.contains(&code));
        let written: Vec<_> = [order.reset_encoders, order.keys, order.other_encoders]
            .concat()
            .iter()
            .map(|c| (c.layer, c.slot, direction.keycode(c)))
            .collect();
        let expected: Vec<_> = array(field(&case, "writes"))
            .iter()
            .map(|w| {
                let w = object(w);
                let (a, b) = (byte(&w, "a"), byte(&w, "b"));
                let slot = if flag(&w, "encoder") {
                    Slot::Encoder { index: a, direction: b }
                } else {
                    Slot::Key { row: a, col: b }
                };
                (byte(&w, "layer"), slot, int(&w, "keycode"))
            })
            .collect();
        assert_eq!(written, expected, "{case:?}");
    }
}

fn pair(value: &Value) -> (u32, u32) {
    let pair = array(value);
    (number(&pair[0]) as u32, number(&pair[1]) as u32)
}

fn positions(value: &Value) -> Vec<MatrixPos> {
    array(value).iter().map(|v| MatrixPos::new(pair(v).0, pair(v).1)).collect()
}

#[test]
fn auto_move_walks_the_same_keys() {
    let cases = golden("walks");
    assert!(cases.len() >= 48);
    for case in cases {
        let layout = parse_kle(&array(field(&case, "kle"))).unwrap();
        let choices = array(field(&case, "choices")).iter().map(pair).collect();
        let selectable = selectable_keys(&layout.keys, &choices);
        assert_eq!(selectable, positions(field(&case, "selectable")), "{case:?}");
        let sorted = sort_by_view_matrix(&selectable, optional(&case, "viewMatrix"));
        assert_eq!(sorted, positions(field(&case, "sorted")), "{case:?}");
        for next in array(field(&case, "next")).iter().map(object) {
            let from = pair(field(&next, "from"));
            let to = optional(&next, "to").map(pair).map(|(r, c)| MatrixPos::new(r, c));
            assert_eq!(next_advance_key(&sorted, MatrixPos::new(from.0, from.1)), to, "{case:?}");
        }
    }
}

fn tables() -> HashMap<String, KeymapRewriteTable> {
    let all = parse(include_str!("fixtures/session.json")).unwrap();
    let named = object(field(all.as_object().unwrap(), "tables"));
    named
        .iter()
        .map(|(name, map)| {
            let map: IndexMap<String, String> = object(map)
                .iter()
                .map(|(k, v)| (k.to_string_lossy().into_owned(), v.as_str().unwrap().to_owned()))
                .collect();
            let table = build_keymap_rewrite_table(&KeycodeTable::new(6), &map).unwrap();
            (name.to_string_lossy().into_owned(), table)
        })
        .collect()
}

#[test]
fn the_apply_dialog_behaves_as_the_hook() {
    let tables = tables();
    let table_of = |step: &Object| {
        optional(step, "table").map(|name| tables.get(name.as_str().unwrap()).unwrap().clone())
    };
    let cases = golden("prompts");
    assert!(cases.len() >= 21);
    for case in cases {
        let mut prompt = KeymapApplyPrompt::new(&text(&case, "layout"), table_of(&case), 0);
        let (mut restore_seq, mut confirmed) = (0, None);
        for (i, step) in array(field(&case, "steps")).iter().map(object).enumerate() {
            let (mut started, mut select) = (false, false);
            match text(&step, "op").as_str() {
                "observe" => {
                    restore_seq = u64::try_from(int(&step, "restoreSeq")).unwrap();
                    prompt.observe(&text(&step, "layout"), table_of(&step).as_ref(), restore_seq);
                }
                "pick" => {
                    prompt.layout_picked();
                    prompt.observe(&text(&step, "layout"), table_of(&step).as_ref(), restore_seq);
                }
                "request" => {
                    let name = optional(&step, "name").map(|n| n.as_str().unwrap());
                    prompt.request(flag(&step, "editable"), name);
                }
                "cancel" => prompt.cancel(),
                "confirm" => {
                    if let Some(next) = prompt.confirm() {
                        confirmed = Some(next);
                        started = true;
                    }
                }
                _ => {
                    if let Some(confirmed) = confirmed.take() {
                        let error = optional(&step, "error").map(|e| e.as_str().unwrap().to_owned());
                        select = prompt.finish(&confirmed, error) == Finished::SelectQwerty;
                    }
                }
            }
            let pending = prompt.pending().map(|p| (p.id.clone(), p.name.clone()));
            let expected = optional(&step, "pending").map(object).map(|p| (text(&p, "id"), text(&p, "name")));
            assert_eq!(pending, expected, "{case:?} {i}");
            let error = optional(&step, "error").map(|e| e.as_str().unwrap());
            assert_eq!(prompt.error(), error, "{case:?} {i}");
            let observed = (prompt.is_applying(), started, select);
            let expected = (flag(&step, "applying"), flag(&step, "started"), flag(&step, "selectQwerty"));
            assert_eq!(observed, expected, "{case:?} {i}");
        }
    }
}

fn device(value: &Value, index: usize) -> Device {
    let d = object(value);
    let info = DeviceInfo {
        vendor_id: u16::try_from(int(&d, "vendorId")).unwrap(),
        product_id: u16::try_from(int(&d, "productId")).unwrap(),
        product_name: text(&d, "productName"),
        serial_number: text(&d, "serialNumber"),
        device_type: DeviceType::Vial,
    };
    // A device recorded without a path gets one of its own.
    let path = d.get("path").and_then(Value::as_str).map_or_else(|| index.to_string(), str::to_owned);
    Device { info, path: CString::new(path).unwrap() }
}

#[test]
fn the_last_keyboard_is_restored_as_the_hook_does() {
    let cases = golden("restores");
    assert!(cases.len() >= 16);
    for case in cases {
        let last = optional(&case, "last").and_then(LastDevice::from_value);
        let mut restore = SessionRestore::new(flag(&case, "enabled"), last, 0);
        let mut connected = Vec::new();
        for list in array(field(&case, "lists")).iter().map(object) {
            let at = u64::try_from(int(&list, "at")).unwrap();
            // Opened, or being opened, by hand.
            let by_hand = |key| optional(&list, key).is_some_and(|v| *v == Value::Bool(true));
            if by_hand("open") || by_hand("connecting") {
                restore.give_up();
            }
            let recorded = array(field(&list, "devices"));
            let devices: Vec<_> = recorded.iter().enumerate().map(|(i, d)| device(d, i)).collect();
            let places: HashMap<CString, String> = recorded
                .iter()
                .zip(&devices)
                .filter_map(|(value, device)| {
                    let place = object(value).get("place")?.as_str()?.to_owned();
                    Some((device.path.clone(), place))
                })
                .collect();
            if let Some(found) = restore.on_devices(&devices, at, &|d| places.get(&d.path).cloned()) {
                let serial = found.info.serial_number.clone();
                let path = found.path.to_string_lossy().into_owned();
                connected.push((at, i64::from(found.info.vendor_id), serial, path));
            }
        }
        let expected: Vec<_> = array(field(&case, "connected"))
            .iter()
            .map(object)
            .map(|c| {
                let path = c.get("path").and_then(Value::as_str).map(str::to_owned);
                (u64::try_from(int(&c, "at")).unwrap(), int(&c, "vendorId"), text(&c, "serialNumber"), path)
            })
            .collect();
        // A device recorded without a path is compared without one.
        let connected: Vec<_> = connected
            .into_iter()
            .zip(&expected)
            .map(|((at, vendor, serial, path), expected)| {
                (at, vendor, serial, expected.3.as_ref().map(|_| path))
            })
            .collect();
        assert_eq!(connected.len(), array(field(&case, "connected")).len(), "{case:?}");
        assert_eq!(connected, expected, "{case:?}");
    }
}

#[test]
fn the_auto_lock_fires_when_the_hook_does() {
    let all = parse(include_str!("fixtures/session.json")).unwrap();
    let cases = array(field(all.as_object().unwrap(), "autoLocks"));
    assert!(cases.len() >= 3);
    for case in cases {
        let (mut timer, mut now, mut fired) = (AutoLock::default(), 0, Vec::new());
        for (i, step) in array(&case).iter().map(object).enumerate() {
            let inputs = object(field(&step, "inputs"));
            timer.update(
                AutoLockInputs {
                    unlocked: flag(&inputs, "unlocked"),
                    minutes: u32::try_from(int(&inputs, "minutes")).unwrap(),
                    activity: u64::try_from(int(&inputs, "activity")).unwrap(),
                    suspended: flag(&inputs, "suspended"),
                },
                now,
            );
            now += u64::try_from(int(&step, "advance")).unwrap();
            if let Some(at) = timer.deadline_ms().filter(|&at| at <= now)
                && timer.fire(at)
            {
                fired.push(at);
            }
            let expected: Vec<_> = array(field(&step, "fired")).iter().map(|v| number(v) as u64).collect();
            assert_eq!(fired, expected, "{case:?} {i}");
        }
    }
}

#[test]
fn the_app_wide_defaults_match() {
    let cases = golden("defaults");
    assert!(cases.len() >= 4);
    for case in cases {
        let app = FakeApp::default();
        for (key, value) in object(field(&case, "config")).iter() {
            app.put(&key.to_string_lossy(), value.clone());
        }
        let (prefs, _) = app_defaults(&app);
        assert_eq!(prefs.keyboard_layout.to_string_lossy(), text(&case, "keyboardLayout"), "{case:?}");
        let flags = (prefs.auto_advance, prefs.layer_panel_open, prefs.quick_select);
        let expected =
            (flag(&case, "autoAdvance"), flag(&case, "layerPanelOpen"), flag(&case, "quickSelect"));
        assert_eq!(flags, expected, "{case:?}");
        let texts = [prefs.basic_view_type, prefs.split_key_mode];
        assert_eq!(texts, [text(&case, "basicViewType"), text(&case, "splitKeyMode")], "{case:?}");
    }
}

#[test]
fn a_patched_number_is_clamped_as_the_setters_clamp_it() {
    let (defaults, new_file) = app_defaults(&FakeApp::default());
    let cases = golden("clamps");
    assert!(cases.len() >= 14);
    for case in cases {
        for key in ["keyEditorZoom", "layerHoverPreviewDelayMs", "layerHoverAutoSwitchMs"] {
            let mut settings = KeyboardSettings::new("0xA1", None, &defaults, &new_file).unwrap();
            let mut patch = Object::new();
            patch.insert(key, field(&case, "input").clone());
            settings.apply(&SettingsChange::Fields(patch), &defaults).unwrap();
            assert_eq!(settings.values.get(key), Some(field(&case, key)), "{key} {case:?}");
        }
    }
}
