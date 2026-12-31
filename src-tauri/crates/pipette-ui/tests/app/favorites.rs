// SPDX-License-Identifier: GPL-2.0-or-later
//! The favorites column of the entry dialogs and the macro editor.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use gpui_kit::{ElementId, TestAppContext};
use pipette_keyboard_stores::{FavoriteType, list_favorites, save_favorite};
use pipette_ui::state::app_state;

use crate::rig::{Rig, start};

fn name(id: &str) -> ElementId {
    ElementId::Name(id.to_owned().into())
}

fn part(part: &str, id: &str) -> ElementId {
    name(&format!("favorite-{part}-{id}"))
}

/// The labels and ids of the saved `ty` favorites, newest first.
fn stored(cx: &mut TestAppContext, ty: FavoriteType) -> Vec<(String, String)> {
    let stores = cx.update(|cx| app_state(cx).backend().services.stores.clone());
    let entries = list_favorites(&stores, ty).unwrap();
    entries
        .iter()
        .map(|e| {
            let label = e.get("label").and_then(|v| v.as_str()).unwrap_or_default().to_owned();
            (label, e.id().unwrap().to_string_lossy().into_owned())
        })
        .collect()
}

fn open_tap_dance(rig: &Rig, cx: &mut TestAppContext, index: usize) {
    rig.click(cx, "picker-tab-tapDance");
    rig.click(cx, name(&format!("td-tile-{index}")));
    rig.wait(cx, "the column", |rig, cx| rig.exists(cx, "favorite-store-content"));
}

fn save_as(rig: &Rig, cx: &mut TestAppContext, label: &str) {
    rig.click(cx, "favorite-store-save-input");
    rig.type_text(cx, label);
    rig.click(cx, "favorite-store-save-submit");
}

/// Waits until the column lists the favorite labelled `label`, and gives its
/// id.
fn listed(rig: &Rig, cx: &mut TestAppContext, ty: FavoriteType, label: &str) -> String {
    let mut id = String::new();
    rig.wait(cx, "the favorite", |rig, cx| {
        let found = stored(cx, ty).into_iter().find(|(l, _)| l == label);
        id = found.map(|(_, id)| id).unwrap_or_default();
        !id.is_empty() && rig.exists(cx, part("card", &id))
    });
    id
}

fn tap_dance(rig: &Rig, cx: &mut TestAppContext, index: usize) -> (u16, u16) {
    let entry = rig.snapshot(cx).keyboard.as_ref().unwrap().tap_dance(index).unwrap();
    (entry.on_tap, entry.on_hold)
}

#[gpui_kit::test]
fn a_saved_entry_is_loaded_into_the_draft_alone(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    let sample = tap_dance(&rig, cx, 0);
    let empty = tap_dance(&rig, cx, 1);
    assert_ne!(sample, empty);
    open_tap_dance(&rig, cx, 0);
    save_as(&rig, cx, "home row");
    let id = listed(&rig, cx, FavoriteType::TapDance, "home row");
    // The label goes once it is stored.
    assert_eq!(rig.find(cx, "favorite-store-save-input").value(), Some(""));
    rig.click(cx, "td-modal-close");

    open_tap_dance(&rig, cx, 1);
    // An entry that does nothing is not kept.
    rig.click(cx, "favorite-store-save-input");
    rig.type_text(cx, "nothing");
    assert_eq!(rig.find(cx, "favorite-store-save-submit").disabled(), Some(true));
    let id_card = part("card", &id);
    rig.wait(cx, "the list", |rig, cx| rig.exists(cx, id_card.clone()));
    rig.click(cx, part("load", &id));
    rig.wait(cx, "the draft", |rig, cx| rig.find(cx, "td-modal-save").disabled() != Some(true));
    assert_eq!(tap_dance(&rig, cx, 1), empty, "the keyboard is untouched");
    rig.click(cx, "td-modal-save");
    rig.wait(cx, "the write", |rig, cx| tap_dance(rig, cx, 1) == sample);
}

#[gpui_kit::test]
fn a_favorite_is_renamed_and_deleted_once_confirmed(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    rig.with(cx, |window, _| window.activate_window());
    open_tap_dance(&rig, cx, 0);
    save_as(&rig, cx, "a");
    let a = listed(&rig, cx, FavoriteType::TapDance, "a");
    save_as(&rig, cx, "b");
    let b = listed(&rig, cx, FavoriteType::TapDance, "b");

    rig.click(cx, part("label", &a));
    rig.press(cx, "secondary-a");
    rig.type_text(cx, "new a");
    // Another rename keeps the name being typed.
    rig.click(cx, part("label", &b));
    listed(&rig, cx, FavoriteType::TapDance, "new a");
    rig.press(cx, "escape");
    assert!(rig.exists(cx, "td-modal"), "Escape left the rename, not the dialog");

    rig.click(cx, part("delete", &b));
    assert_eq!(stored(cx, FavoriteType::TapDance).len(), 2);
    rig.click(cx, part("delete-cancel", &b));
    rig.click(cx, part("delete", &b));
    rig.click(cx, part("delete-confirm", &b));
    rig.wait(cx, "gone", |rig, cx| !rig.exists(cx, part("card", &b)));
    assert_eq!(stored(cx, FavoriteType::TapDance).len(), 1);
}

#[gpui_kit::test]
fn favorites_are_exported_and_imported_off_the_windows_thread(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    let seen: Arc<Mutex<Vec<(&'static str, bool)>>> = Arc::default();
    let executor = cx.executor();
    let record = Arc::clone(&seen);
    cx.update(|cx| {
        let layouts = app_state(cx).layouts.clone();
        layouts.update(cx, |layouts, _| {
            layouts.watch_files(Arc::new(move |step| {
                record.lock().unwrap().push((step, executor.is_main_thread()));
            }));
        });
    });
    let sample = tap_dance(&rig, cx, 0);
    open_tap_dance(&rig, cx, 0);
    save_as(&rig, cx, "one");
    let id = listed(&rig, cx, FavoriteType::TapDance, "one");

    let all = rig.user_data().join("all.json");
    rig.click(cx, "favorite-store-export-btn");
    rig.wait(cx, "the save dialog", |_, cx| cx.did_prompt_for_new_path());
    rig.save_as(cx, all.clone());
    rig.wait(cx, "the file", |_, _| all.exists());
    let exported: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&all).unwrap()).unwrap();
    assert_eq!(exported["categories"]["td"][0]["data"]["onTap"], "KC_A");

    let import = |rig: &Rig, cx: &mut TestAppContext, button: &'static str, path: PathBuf| {
        rig.click(cx, button);
        rig.choose_file(cx, path);
    };
    // What is there already is skipped.
    import(&rig, cx, "favorite-store-import-btn", all.clone());
    rig.wait(cx, "the result", |rig, cx| rig.exists(cx, "favorite-store-import-result"));
    assert_eq!(rig.label(cx, "favorite-store-import-result"), "No entries were imported");
    rig.click(cx, part("delete", &id));
    rig.click(cx, part("delete-confirm", &id));
    rig.wait(cx, "gone", |_, cx| stored(cx, FavoriteType::TapDance).is_empty());
    import(&rig, cx, "favorite-store-import-btn", all.clone());
    rig.wait(cx, "imported", |_, cx| stored(cx, FavoriteType::TapDance).len() == 1);
    rig.wait(cx, "the result", |rig, cx| {
        rig.label(cx, "favorite-store-import-result") == "Imported 1 entries"
    });
    rig.click(cx, "td-modal-close");

    // The import of one into the dialog changes its draft alone.
    open_tap_dance(&rig, cx, 1);
    let before = tap_dance(&rig, cx, 1);
    import(&rig, cx, "favorite-store-import-current", all.clone());
    rig.wait(cx, "the draft", |rig, cx| rig.find(cx, "td-modal-save").disabled() != Some(true));
    assert_eq!(tap_dance(&rig, cx, 1), before);
    rig.click(cx, "td-modal-save");
    rig.wait(cx, "the write", |rig, cx| tap_dance(rig, cx, 1) == sample);

    let bad = rig.user_data().join("bad.json");
    std::fs::write(&bad, "{}").unwrap();
    // The dialog closed with the write.
    open_tap_dance(&rig, cx, 1);
    import(&rig, cx, "favorite-store-import-current", bad);
    rig.wait(cx, "the refusal", |rig, cx| rig.exists(cx, "favorite-store-error"));
    let steps = seen.lock().unwrap().clone();
    assert!(steps.iter().any(|(s, _)| *s == "write") && steps.iter().any(|(s, _)| *s == "read"));
    assert!(steps.iter().all(|&(_, main)| !main), "{steps:?}");
}

#[gpui_kit::test]
fn a_macro_favorite_fills_the_shown_macro(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    rig.click(cx, "picker-tab-macro");
    rig.click(cx, "macro-tile-0");
    rig.wait(cx, "the unlock dialog", |rig, cx| rig.exists(cx, "unlock-dialog"));
    rig.unlock(cx);
    rig.wait(cx, "the dialog gone", |rig, cx| !rig.exists(cx, "unlock-dialog"));
    let stores = cx.update(|cx| app_state(cx).backend().services.stores.clone());
    let body = r#"{"type":"macro","data":[["text","hello"]]}"#;
    save_favorite(&stores, FavoriteType::Macro, body, "greeting").unwrap();

    rig.click(cx, "macro-tile-1");
    rig.wait(cx, "the column", |rig, cx| rig.exists(cx, "favorite-store-content"));
    let id = listed(&rig, cx, FavoriteType::Macro, "greeting");
    rig.click(cx, part("load", &id));
    rig.wait(cx, "the draft", |rig, cx| rig.find(cx, "macro-save").disabled() != Some(true));
    let written = |rig: &Rig, cx: &mut TestAppContext| {
        rig.snapshot(cx).keyboard.as_ref().unwrap().data.macro_buffer.clone()
    };
    let before = written(&rig, cx);
    assert!(!before.windows(2).any(|w| w == [f64::from(b'h'), f64::from(b'e')]));
    rig.click(cx, "macro-save");
    rig.wait(cx, "the write", |rig, cx| {
        written(rig, cx).windows(2).any(|w| w == [f64::from(b'h'), f64::from(b'e')])
    });
}
