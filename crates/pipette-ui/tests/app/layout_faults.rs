// SPDX-License-Identifier: GPL-2.0-or-later
//! The saved layouts and files when a write, the keyboard or the disk fails,
//! and what the user typed or confirmed meanwhile.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui_kit::{ElementId, TestAppContext};
use pipette_ui::state::{SavedEntry, app_state};

use crate::rig::{Rig, start};

fn name(id: &str) -> ElementId {
    ElementId::Name(id.to_owned().into())
}

fn part(part: &str, id: &str) -> ElementId {
    name(&format!("layout-entry-{part}-{id}"))
}

fn entries(cx: &mut TestAppContext) -> Vec<SavedEntry> {
    cx.update(|cx| app_state(cx).layouts.read(cx).entries().to_vec())
}

fn labels(cx: &mut TestAppContext) -> Vec<String> {
    entries(cx).into_iter().map(|e| e.label).collect()
}

fn entry(cx: &mut TestAppContext, label: &str) -> SavedEntry {
    entries(cx).into_iter().find(|e| e.label == label).unwrap()
}

fn errors(cx: &mut TestAppContext) -> pipette_ui::state::Errors {
    cx.update(|cx| app_state(cx).layouts.read(cx).errors())
}

fn imported(cx: &mut TestAppContext) -> bool {
    cx.update(|cx| app_state(cx).layouts.read(cx).imported())
}

fn idle(rig: &Rig, cx: &mut TestAppContext) {
    rig.wait(cx, "idle", |_, cx| {
        cx.update(|cx| {
            let layouts = app_state(cx).layouts.read(cx);
            !layouts.busy() && !layouts.saving()
        })
    });
}

/// Gives what runs off the window's thread the time to end.
fn settle(rig: &Rig, cx: &mut TestAppContext) {
    for _ in 0..30 {
        rig.frame(cx);
        cx.executor().advance_clock(Duration::from_millis(16));
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn save(rig: &Rig, cx: &mut TestAppContext, label: &str) {
    let count = entries(cx).len();
    cx.update(|cx| {
        let layouts = app_state(cx).layouts.clone();
        layouts.update(cx, |layouts, cx| layouts.save(label, None, cx));
    });
    rig.wait(cx, "a save", |_, cx| entries(cx).len() == count + 1);
}

fn overwrite(rig: &Rig, cx: &mut TestAppContext, label: &str) {
    let old = entry(cx, label).id;
    cx.update(|cx| {
        let layouts = app_state(cx).layouts.clone();
        layouts.update(cx, |layouts, cx| layouts.save(label, Some(old), cx));
    });
    idle(rig, cx);
    settle(rig, cx);
}

fn open_save_tab(rig: &Rig, cx: &mut TestAppContext) {
    rig.open_menu(cx);
    rig.click(cx, "overlay-tabs-tab-data");
    rig.wait(cx, "the Save tab", |rig, cx| rig.exists(cx, "overlay-data-panel"));
}

fn uid(rig: &Rig, cx: &mut TestAppContext) -> String {
    rig.snapshot(cx).keyboard.as_ref().unwrap().uid()
}

fn snapshots_dir(rig: &Rig, uid: &str) -> PathBuf {
    rig.user_data().join("sync/keyboards").join(uid).join("snapshots")
}

fn body_of(dir: &Path) -> PathBuf {
    let files = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path());
    files.into_iter().find(|p| p.extension().is_some_and(|e| e == "pipette")).unwrap()
}

fn json(path: &Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn unlock_first(rig: &Rig, cx: &mut TestAppContext) {
    cx.update(|cx| {
        let editor = app_state(cx).editor.clone();
        editor.update(cx, |editor, cx| editor.request_unlock(cx));
    });
    rig.wait(cx, "the unlock dialog", |rig, cx| rig.exists(cx, "unlock-dialog"));
    rig.unlock(cx);
}

fn write_first_key(rig: &Rig, cx: &mut TestAppContext, code: u16) {
    cx.update(|cx| {
        let editor = app_state(cx).editor.clone();
        editor.update(cx, |editor, cx| {
            editor.open_popover(pipette_session::Slot::Key { row: 0, col: 0 }, false, cx);
            editor.popover_raw(i64::from(code), true, cx);
            editor.deselect(cx);
        });
    });
    rig.wait(cx, "the write", |rig, _| rig.plug.key(0, 0, 0) == code);
    rig.settled(cx);
}

#[gpui_kit::test]
fn an_overwrite_at_the_limit_keeps_the_count_and_the_hub_post(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    for i in 0..30 {
        save(&rig, cx, &format!("L{i}"));
    }
    let uid = uid(&rig, cx);
    let stores = cx.update(|cx| app_state(cx).backend().services.stores.clone());
    let old = entry(cx, "L3").id;
    pipette_keyboard_stores::set_snapshot_hub_post_id(&stores, &uid, &old, Some("post-3")).unwrap();
    cx.update(|cx| {
        let layouts = app_state(cx).layouts.clone();
        layouts.update(cx, |layouts, cx| layouts.refresh(cx));
    });
    rig.wait(cx, "the post", |_, cx| entry(cx, "L3").hub_post_id.is_some());

    overwrite(&rig, cx, "L3");

    assert_eq!(errors(cx).store, None);
    let new = entry(cx, "L3");
    assert_eq!((entries(cx).len(), new.hub_post_id.as_deref()), (30, Some("post-3")));
    assert_ne!(new.id, old);
}

#[cfg(unix)]
#[gpui_kit::test]
fn a_layout_stored_without_its_keyboard_name_is_saved(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt as _;
    let rig = start(cx, "");
    rig.connect(cx);
    save(&rig, cx, "one");
    // The name kept differs, so that a save has to write it, and cannot.
    let meta = rig.user_data().join("sync/meta");
    for file in std::fs::read_dir(&meta).unwrap().flatten() {
        let text = std::fs::read_to_string(file.path()).unwrap();
        std::fs::write(file.path(), text.replace("Virtual Keyboard", "Other name")).unwrap();
    }
    std::fs::set_permissions(&meta, std::fs::Permissions::from_mode(0o555)).unwrap();
    overwrite(&rig, cx, "one");
    let overwritten = (errors(cx).store, labels(cx));
    save(&rig, cx, "two");
    let saved = errors(cx).store;
    std::fs::set_permissions(&meta, std::fs::Permissions::from_mode(0o755)).unwrap();

    assert_eq!(overwritten, (None, vec!["one".to_owned()]));
    assert_eq!(saved, None);
}

/// The index entry of the only snapshot, and its body.
fn stored(dir: &Path) -> (serde_json::Value, String) {
    let index = json(&dir.join("index.json"));
    (index["entries"][0].clone(), std::fs::read_to_string(body_of(dir)).unwrap())
}

#[gpui_kit::test]
fn an_export_changes_nothing_in_the_store(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    save(&rig, cx, "one");
    let dir = snapshots_dir(&rig, &uid(&rig, cx));
    // Without settings, as a keyboard without them saves it.
    let body = body_of(&dir);
    let mut value = json(&body);
    value["qmkSettings"] = serde_json::json!({});
    std::fs::write(&body, serde_json::to_string_pretty(&value).unwrap()).unwrap();
    let before = stored(&dir);

    open_save_tab(&rig, cx);
    let id = entry(cx, "one").id;
    let out = rig.user_data().join("out.vil");
    rig.click(cx, name(&format!("layout-entry-export-{id}-vil")));
    rig.save_as(cx, out.clone());
    rig.wait(cx, "the file", |_, _| out.exists());
    idle(&rig, cx);
    settle(&rig, cx);

    assert_eq!(stored(&dir), before);
    let exported = json(&out);
    assert!(!exported["settings"].as_object().unwrap().is_empty(), "the file has the settings");
}

#[gpui_kit::test]
fn a_layout_of_the_format_before_is_rewritten_only_once_the_load_is_confirmed(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    unlock_first(&rig, cx);
    save(&rig, cx, "one");
    let dir = snapshots_dir(&rig, &uid(&rig, cx));
    let body = body_of(&dir);
    let mut value = json(&body);
    value["version"] = serde_json::json!(1);
    // A key the keyboard has not, so that the load asks.
    value["keymap"]["0,99,99"] = serde_json::json!(4);
    for key in ["definition", "viaProtocol", "vialProtocol", "featureFlags"] {
        value.as_object_mut().unwrap().remove(key);
    }
    std::fs::write(&body, serde_json::to_string_pretty(&value).unwrap()).unwrap();
    let before = stored(&dir);
    open_save_tab(&rig, cx);
    let id = entry(cx, "one").id;

    rig.click(cx, part("load", &id));
    rig.click(cx, part("load-confirm", &id));
    rig.wait(cx, "the question", |rig, cx| rig.exists(cx, "file-question"));
    rig.click(cx, "file-question-cancel");
    settle(&rig, cx);
    assert_eq!(stored(&dir), before);

    rig.click(cx, part("load", &id));
    rig.click(cx, part("load-confirm", &id));
    rig.wait(cx, "the question", |rig, cx| rig.exists(cx, "file-question"));
    rig.click(cx, "file-question-confirm");
    rig.wait(cx, "the rewrite", |_, _| stored(&dir).1 != before.1);
    let (after, text) = stored(&dir);
    assert_eq!(serde_json::from_str::<serde_json::Value>(&text).unwrap()["version"], 2);
    // A rewrite, not an edit of the user: the clock of the body moves 1 ms.
    // Milliseconds into the hour of `...THH:MM:SS.mmmZ`.
    let ms = |entry: &serde_json::Value| {
        let clock = entry["clocks"]["body"].as_str().unwrap();
        let part = |from: usize, to: usize| clock[from..to].parse::<u32>().unwrap();
        part(14, 16) * 60_000 + part(17, 19) * 1000 + part(20, 23)
    };
    assert_eq!(ms(&after), (ms(&before.0) + 1) % 3_600_000);
}

#[gpui_kit::test]
fn a_keyboard_left_partly_written_is_still_reported_after_it_is_gone(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    unlock_first(&rig, cx);
    write_first_key(&rig, cx, 0x04);
    save(&rig, cx, "one");
    write_first_key(&rig, cx, 0x05);
    let id = entry(cx, "one").id;
    open_save_tab(&rig, cx);
    rig.click(cx, part("load", &id));
    rig.plug.unplug_after(40);
    rig.click(cx, part("load-confirm", &id));

    rig.wait(cx, "the device list", |rig, cx| rig.snapshot(cx).keyboard.is_none());
    rig.wait(cx, "the report on the list", |rig, cx| rig.exists(cx, "layout-store-error-banner"));
    assert_eq!(errors(cx).store, Some("error.applyNotRolledBack"));
    rig.plug.plug_in();
    rig.connect(cx);
    settle(&rig, cx);
    assert!(rig.exists(cx, "layout-store-error-banner"), "still there once connected again");

    // An apply that goes through ends it.
    cx.update(|cx| {
        let layouts = app_state(cx).layouts.clone();
        layouts.update(cx, |layouts, cx| layouts.load(&id, cx));
    });
    rig.wait(cx, "no report", |rig, cx| !rig.exists(cx, "layout-store-error-banner"));
}

#[gpui_kit::test]
fn a_json_apply_stops_at_the_first_failure_and_names_what_was_written(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    rig.click(cx, name("picker-tab-tapDance"));
    rig.click(cx, "tap-dance-json-editor-btn");
    rig.wait(cx, "the JSON editor", |rig, cx| rig.exists(cx, "json-editor"));
    let count = usize::from(rig.snapshot(cx).keyboard.as_ref().unwrap().dynamic_counts.tap_dance);
    let lines = vec![r#"["KC_B","KC_NO","KC_NO","KC_NO",150]"#; count];
    rig.click(cx, "json-editor-textarea");
    rig.press(cx, "secondary-a");
    rig.type_text(cx, &format!("[{}]", lines.join(",")));
    // The write of entry 1.
    rig.plug.fail_once(&[0xfe, 0x0d, 0x02, 1]);
    rig.click(cx, "json-editor-apply");
    rig.wait(cx, "the error", |rig, cx| rig.exists(cx, "json-editor-error"));
    settle(&rig, cx);
    let keyboard = rig.snapshot(cx).keyboard.clone().unwrap();
    let written: Vec<usize> =
        (0..count).filter(|i| keyboard.tap_dance(*i).is_some_and(|e| e.on_tap == 5)).collect();
    assert_eq!(written, [0]);
    let message = rig.label(cx, "json-editor-error");
    assert!(message.ends_with("Written before it failed: 0"), "{message}");
}

#[gpui_kit::test]
fn a_name_being_typed_is_kept_when_another_is_renamed(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    save(&rig, cx, "a");
    save(&rig, cx, "b");
    let (a, b) = (entry(cx, "a").id, entry(cx, "b").id);
    rig.with(cx, |window, _| window.activate_window());
    open_save_tab(&rig, cx);
    rig.click(cx, part("label", &a));
    rig.press(cx, "secondary-a");
    rig.type_text(cx, "new a");
    rig.click(cx, part("label", &b));
    rig.wait(cx, "the rename", |_, cx| labels(cx).contains(&"new a".to_owned()));
    assert!(rig.exists(cx, part("rename-input", &b)));
}

#[gpui_kit::test]
fn a_new_import_drops_the_last_success_and_an_unknown_protocol_asks(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    unlock_first(&rig, cx);
    save(&rig, cx, "one");
    let dir = snapshots_dir(&rig, &uid(&rig, cx));
    let mut value = json(&body_of(&dir));
    let good = rig.user_data().join("good.pipette");
    std::fs::write(&good, value.to_string()).unwrap();
    value.as_object_mut().unwrap().remove("vialProtocol");
    let unknown = rig.user_data().join("unknown.pipette");
    std::fs::write(&unknown, value.to_string()).unwrap();
    let import = |rig: &Rig, cx: &mut TestAppContext, path: PathBuf| {
        rig.open_settings(cx);
        rig.click(cx, "overlay-import-vil");
        rig.choose_file(cx, path);
    };

    import(&rig, cx, good);
    rig.wait(cx, "imported", |_, cx| imported(cx));
    import(&rig, cx, unknown);
    rig.wait(cx, "the question", |rig, cx| rig.exists(cx, "file-question"));
    assert!(!imported(cx));
    let text = rig.label(cx, "file-question");
    assert!(text.contains("protocol"), "{text}");
    rig.click(cx, "file-question-confirm");
    rig.wait(cx, "imported", |_, cx| imported(cx));
}

#[gpui_kit::test]
fn files_are_read_parsed_and_written_off_the_windows_thread(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    unlock_first(&rig, cx);
    save(&rig, cx, "one");
    let seen: Arc<Mutex<Vec<(&'static str, bool)>>> = Arc::default();
    let executor = cx.executor();
    // The window's thread is told from the others.
    let window_thread = executor.clone();
    assert!(cx.update(|_| window_thread.is_main_thread()));
    let record = Arc::clone(&seen);
    cx.update(|cx| {
        let layouts = app_state(cx).layouts.clone();
        layouts.update(cx, |layouts, _| {
            layouts.watch_files(Arc::new(move |step| {
                record.lock().unwrap().push((step, executor.is_main_thread()));
            }));
        });
    });
    let taken = || std::mem::take(&mut *seen.lock().unwrap());
    let off = |steps: &[(&'static str, bool)], wanted: &[&str]| {
        for step in wanted {
            assert!(steps.iter().any(|(s, _)| s == step), "{step} in {steps:?}");
        }
        assert!(steps.iter().all(|&(_, main)| !main), "{steps:?}");
    };

    open_save_tab(&rig, cx);
    let out = rig.user_data().join("out.vil");
    rig.click(cx, "layout-store-current-export-vil");
    rig.save_as(cx, out.clone());
    rig.wait(cx, "the export", |_, _| out.exists());
    idle(&rig, cx);
    off(&taken(), &["write"]);

    rig.open_settings(cx);
    rig.click(cx, "overlay-import-vil");
    rig.choose_file(cx, out.clone());
    rig.wait(cx, "imported", |_, cx| imported(cx));
    off(&taken(), &["read", "parse"]);

    rig.open_settings(cx);
    rig.click(cx, "overlay-sideload-json");
    rig.choose_file(cx, out.clone());
    rig.wait(cx, "the refusal", |_, cx| errors(cx).sideload.is_some());
    off(&taken(), &["read", "parse"]);

    let uid = uid(&rig, cx);
    let id = entry(cx, "one").id;
    rig.click(cx, "menu-button");
    rig.click(cx, "picker-tab-keyboard");
    rig.click(cx, "picker-source-file");
    rig.wait(cx, "the list", |rig, cx| rig.exists(cx, name(&format!("picker-stored-{uid}"))));
    rig.click(cx, name(&format!("picker-stored-{uid}")));
    rig.wait(cx, "its layout", |rig, cx| rig.exists(cx, name(&format!("picker-entry-{id}"))));
    rig.click(cx, name(&format!("picker-entry-{id}")));
    rig.wait(cx, "shown", |rig, cx| !rig.exists(cx, "picker-browse-list"));
    off(&taken(), &["parse"]);

    rig.click(cx, "picker-source-device");
    rig.click(cx, "picker-source-file");
    let saved = rig.user_data().join("saved.pipette");
    std::fs::copy(body_of(&snapshots_dir(&rig, &uid)), &saved).unwrap();
    rig.wait(cx, "the load button", |rig, cx| rig.exists(cx, "picker-load-file"));
    rig.click(cx, "picker-load-file");
    rig.choose_file(cx, saved);
    rig.wait(cx, "shown", |rig, cx| !rig.exists(cx, "picker-load-file"));
    off(&taken(), &["read", "parse"]);
}
