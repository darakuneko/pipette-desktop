// SPDX-License-Identifier: GPL-2.0-or-later
//! The windows of the language packs, theme packs and key labels.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{ElementId, TestAppContext, point, px};
use pipette_js_json::Value;
use pipette_keyboard_stores::{StoreContext, list_key_labels};
use pipette_pack_stores::{i18n as language_packs, theme as theme_packs};
use pipette_ui::i18n::Translate as _;
use pipette_ui::state::app_state;
use pipette_ui::theme::{self, ThemeSelection};

use crate::rig::{Rig, start};

fn name(id: &str) -> ElementId {
    ElementId::Name(id.to_owned().into())
}

fn sample(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../sample-packs").join(path)
}

/// Writes `text` as a file of the test's directory.
fn file(rig: &Rig, file: &str, text: &str) -> PathBuf {
    let path = rig.user_data().join(file);
    std::fs::write(&path, text).unwrap();
    path
}

fn stores(cx: &mut TestAppContext) -> StoreContext {
    cx.update(|cx| app_state(cx).backend().services.stores.clone())
}

/// The ids and names of a store's entries, in its order.
fn named(entries: &[pipette_entry_store::Entry]) -> Vec<(String, String)> {
    entries
        .iter()
        .map(|entry| {
            let name = entry.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
            (entry.id().unwrap().to_string_lossy().into_owned(), name)
        })
        .collect()
}

fn languages(cx: &mut TestAppContext) -> Vec<(String, String)> {
    named(&language_packs::list_metas(&stores(cx)).unwrap())
}

fn themes(cx: &mut TestAppContext) -> Vec<(String, String)> {
    named(&theme_packs::list_metas(&stores(cx)).unwrap())
}

fn labels(cx: &mut TestAppContext) -> Vec<(String, String)> {
    named(&list_key_labels(&stores(cx), false).unwrap())
}

fn config(cx: &mut TestAppContext, key: &str) -> String {
    cx.update(|cx| app_state(cx).config.read(cx).text(key).unwrap_or_default().to_owned())
}

fn translated(cx: &mut TestAppContext, key: &str) -> String {
    cx.update(|cx| cx.t(key).to_string())
}

/// Opens a window from the footer of the connected view.
fn open(rig: &Rig, cx: &mut TestAppContext, button: &str, window: &str) {
    // The bar stays in its Edit state once a window was opened from it.
    rig.frame(cx);
    if !rig.exists(cx, name(button)) {
        rig.click(cx, "quick-edit-button");
    }
    rig.click(cx, name(button));
    let list = name(&format!("{window}-list"));
    rig.wait(cx, "the window", |rig, cx| rig.exists(cx, list.clone()));
}

fn import(rig: &Rig, cx: &mut TestAppContext, window: &str, files: Vec<PathBuf>) {
    rig.click(cx, name(&format!("{window}-import-button")));
    cx.simulate_path_prompt_response(move |_| Some(files));
    cx.run_until_parked();
}

fn wait_for(rig: &Rig, cx: &mut TestAppContext, id: &str) {
    let id = name(id);
    rig.wait(cx, "the element", |rig, cx| rig.exists(cx, id.clone()));
}

fn replace_text(rig: &Rig, cx: &mut TestAppContext, text: &str) {
    rig.press(cx, "secondary-a");
    rig.type_text(cx, text);
    rig.press(cx, "enter");
}

#[gpui_kit::test]
fn language_packs_are_imported_chosen_renamed_and_deleted(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    open(&rig, cx, "quick-settings-language", "language-packs");
    wait_for(&rig, cx, "language-packs-row-builtin:en");
    // English stays.
    assert!(!rig.exists(cx, name("language-packs-delete-builtin:en")));

    let bad = file(&rig, "bad.json", "{ not json");
    let dangerous = file(&rig, "danger.json", r#"{"name":"Danger","version":"0.1.0","constructor":"x"}"#);
    let japanese = sample("i18n/i18n-packs-Japanese.json");
    let kyoto = sample("i18n/i18n-packs-Japanese_-_京言葉.json");
    import(&rig, cx, "language-packs", vec![japanese, kyoto, bad, dangerous]);
    wait_for(&rig, cx, "language-packs-error");
    let error = rig.label(cx, "language-packs-error");
    assert!(error.contains("bad.json") && error.contains("danger.json"), "{error}");
    assert_eq!(rig.label(cx, "language-packs-import-feedback"), "Imported 4 files (success 2, failure 2)");
    // What failed changed nothing; two saved packs choose none.
    assert_eq!(languages(cx).len(), 3);
    assert_eq!(config(cx, "language"), "builtin:en");
    let id = languages(cx).into_iter().find(|(_, n)| n == "Japanese").unwrap().0;

    let select = format!("language-packs-select-{id}");
    wait_for(&rig, cx, &select);
    rig.click(cx, name(&select));
    assert_eq!(config(cx, "language"), format!("pack:{id}"));
    assert_eq!(rig.label(cx, "disconnect-button"), "切断");

    rig.click(cx, name(&format!("language-packs-name-{id}")));
    replace_text(&rig, cx, "My Japanese");
    rig.wait(cx, "the new name", |_, cx| languages(cx).iter().any(|(_, n)| n == "My Japanese"));
    // The one in use stays in use under its new name.
    assert_eq!(config(cx, "language"), format!("pack:{id}"));
    assert_eq!(rig.label(cx, "disconnect-button"), "切断");

    rig.click(cx, name(&format!("language-packs-delete-{id}")));
    assert_eq!(languages(cx).len(), 3);
    rig.click(cx, name(&format!("language-packs-confirm-delete-{id}")));
    rig.wait(cx, "the delete", |rig, cx| !rig.exists(cx, name(&format!("language-packs-row-{id}"))));
    assert_eq!(languages(cx).len(), 2);
    assert_eq!(config(cx, "language"), "builtin:en");
    assert_eq!(rig.label(cx, "disconnect-button"), "Disconnect");

    rig.click(cx, "language-packs-modal-close");
    assert!(!rig.exists(cx, "language-packs-modal"));
}

#[gpui_kit::test]
fn one_language_is_chosen_and_its_missing_keys_exported(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    open(&rig, cx, "quick-settings-language", "language-packs");
    let partial = r#"{"name":"Partial","version":"0.1.0","common":{"cancel":"Stop"}}"#;
    let partial = file(&rig, "partial.json", partial);
    import(&rig, cx, "language-packs", vec![partial]);
    rig.wait(cx, "the pack", |_, cx| languages(cx).len() == 2);
    let id = languages(cx).into_iter().find(|(_, n)| n == "Partial").unwrap().0;
    wait_for(&rig, cx, &format!("language-packs-row-{id}"));
    assert_eq!(config(cx, "language"), format!("pack:{id}"));
    assert_eq!(rig.label(cx, "language-packs-import-feedback"), "Imported Partial");
    assert_eq!(rig.label(cx, name(&format!("language-packs-result-{id}"))), "Saved");

    rig.click(cx, name(&format!("language-packs-not-set-keys-{id}")));
    wait_for(&rig, cx, "missing-keys-modal");
    assert!(!rig.exists(cx, "missing-keys-of-common"));
    rig.click(cx, "missing-keys-group-common");
    assert!(rig.exists(cx, "missing-keys-of-common"));
    let template = rig.user_data().join("missing.json");
    rig.click(cx, "missing-keys-modal-export");
    rig.save_as(cx, template.clone());
    rig.wait(cx, "the template", |_, _| template.is_file());
    let text = std::fs::read_to_string(&template).unwrap();
    assert!(text.contains(r#""name": "Partial (template)""#), "{text}");
    assert!(text.contains(r#""version": "0.0.0""#), "{text}");
    let template = pipette_js_json::parse(&text).unwrap();
    let common = template.as_object().and_then(|body| body.get("common")).and_then(Value::as_object);
    let common = common.expect("the common texts");
    // What the pack translates is not asked for.
    assert!(common.get("save").is_some() && common.get("cancel").is_none(), "{text}");
    rig.click(cx, "missing-keys-modal-close");

    let exported = rig.user_data().join("exported.json");
    rig.click(cx, name(&format!("language-packs-export-{id}")));
    rig.save_as(cx, exported.clone());
    rig.wait(cx, "the export", |_, _| exported.is_file());
    let text = std::fs::read_to_string(&exported).unwrap();
    assert!(text.contains(r#""cancel": "Stop""#), "{text}");

    let english = rig.user_data().join("english.json");
    rig.click(cx, name("language-packs-export-builtin:en"));
    rig.save_as(cx, english.clone());
    rig.wait(cx, "English", |_, _| english.is_file());
    assert!(std::fs::read_to_string(&english).unwrap().contains(r#""name": "English""#));
}

#[gpui_kit::test]
fn a_damaged_pack_in_use_leaves_english(cx: &mut TestAppContext) {
    let dir = tempfile::TempDir::new().unwrap();
    let stores = pipette_services::stores::context(dir.path(), Arc::new(|_| {}));
    let pack = std::fs::read_to_string(sample("i18n/i18n-packs-Japanese.json")).unwrap();
    let input = language_packs::SavePackInput {
        pack: Some(pipette_js_json::parse(&pack).unwrap()),
        ..Default::default()
    };
    let meta = language_packs::save_pack(&stores, input).unwrap();
    let id = meta.id().unwrap().to_string_lossy().into_owned();
    let body = language_packs::I18N_PACKS.pack_path(&stores, meta.id().unwrap()).unwrap();
    std::fs::write(body, "{").unwrap();
    let chosen = format!(r#"{{"language": "pack:{id}"}}"#);
    std::fs::write(dir.path().join("config.json"), chosen).unwrap();
    let rig = crate::rig::start_in(cx, dir, crate::wire::Plug::new());
    rig.connect(cx);
    assert_eq!(rig.label(cx, "disconnect-button"), "Disconnect");
    open(&rig, cx, "quick-settings-language", "language-packs");
    wait_for(&rig, cx, &format!("language-packs-row-{id}"));
    assert_eq!(config(cx, "language"), format!("pack:{id}"));
    // What cannot be read cannot be exported, and it is said.
    rig.click(cx, name(&format!("language-packs-export-{id}")));
    wait_for(&rig, cx, &format!("language-packs-result-{id}"));
}

fn packs_changed(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let appearance = app_state(cx).appearance.clone();
        appearance.update(cx, |appearance, cx| appearance.packs_changed(cx));
    });
    cx.run_until_parked();
}

/// Saves pipette-i18n's copy of the sample Japanese pack, whose texts the
/// tests expect, and gives its id.
fn install_japanese(stores: &StoreContext) -> String {
    let copy = "../pipette-i18n/tests/fixtures/sample-packs/i18n/i18n-packs-Japanese.json";
    let pack = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(copy)).unwrap();
    let input = language_packs::SavePackInput {
        pack: Some(pipette_js_json::parse(&pack).unwrap()),
        ..Default::default()
    };
    language_packs::save_pack(stores, input).unwrap().id().unwrap().to_string_lossy().into_owned()
}

#[gpui_kit::test]
fn a_language_deleted_elsewhere_leaves_english_chosen(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    let stores = stores(cx);
    let id = install_japanese(&stores);
    packs_changed(cx);
    cx.update(|cx| {
        let config = app_state(cx).config.clone();
        let value = Value::from(format!("pack:{id}").as_str());
        config.update(cx, |config, cx| config.set("language", value, cx));
    });
    rig.connect(cx);
    assert_eq!(rig.label(cx, "disconnect-button"), "切断");
    language_packs::delete_pack(&stores, &id.as_str().into()).unwrap();
    packs_changed(cx);
    rig.frame(cx);
    assert_eq!(config(cx, "language"), "builtin:en");
    assert_eq!(rig.label(cx, "disconnect-button"), "Disconnect");
}

#[gpui_kit::test]
fn a_language_deleted_while_the_app_was_closed_leaves_english_chosen(cx: &mut TestAppContext) {
    let dir = tempfile::TempDir::new().unwrap();
    let stores = pipette_services::stores::context(dir.path(), Arc::new(|_| {}));
    let id = install_japanese(&stores);
    language_packs::delete_pack(&stores, &id.as_str().into()).unwrap();
    let chosen = format!(r#"{{"language": "pack:{id}"}}"#);
    std::fs::write(dir.path().join("config.json"), chosen).unwrap();
    let _rig = crate::rig::start_in(cx, dir, crate::wire::Plug::new());
    assert_eq!(config(cx, "language"), "builtin:en");
}

#[gpui_kit::test]
fn a_language_no_list_names_stays_chosen_and_reads_as_english(cx: &mut TestAppContext) {
    let rig = start(cx, r#"{"language": "pack:elsewhere"}"#);
    rig.connect(cx);
    assert_eq!(config(cx, "language"), "pack:elsewhere");
    assert_eq!(rig.find(cx, "language-select").value(), Some("English"));
}

/// The three lists, by the folder of each.
const LISTS: [&str; 3] = ["sync/i18n", "sync/themes", "sync/key-labels"];

/// How a list is made unusable: written over with what is no list, or
/// replaced by what cannot be read as a file.
#[derive(Clone, Copy, Debug)]
enum Unusable {
    Damaged,
    Unreadable,
}

fn spoil(root: &Path, how: Unusable) {
    for folder in LISTS {
        let index = root.join(folder).join("index.json");
        match how {
            Unusable::Damaged => std::fs::write(index, "not json").unwrap(),
            Unusable::Unreadable => {
                std::fs::remove_file(&index).unwrap();
                std::fs::create_dir(&index).unwrap();
            }
        }
    }
}

/// The names of the files of a list's folder, besides its packs.
fn files_of(root: &Path, folder: &str) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(root.join(folder))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("index.json"))
        .collect();
    names.sort();
    names
}

/// Starts on three unusable lists with a language and a theme of them chosen,
/// and checks that nothing is chosen anew or written, and that it is said.
fn start_over_unusable_lists(cx: &mut TestAppContext, how: Unusable) {
    let dir = tempfile::TempDir::new().unwrap();
    let stores = pipette_services::stores::context(dir.path(), Arc::new(|_| {}));
    let language = install_japanese(&stores);
    let wave = std::fs::read_to_string(sample("themes/kanagawa-wave.json")).unwrap();
    let input = theme_packs::SaveThemeInput {
        pack: Some(pipette_js_json::parse(&wave).unwrap()),
        ..Default::default()
    };
    let theme_id =
        theme_packs::save_pack(&stores, input).unwrap().id().unwrap().to_string_lossy().into_owned();
    pipette_keyboard_stores::import_key_label_files(&stores, &[sample("key-labels/onishi.json")]);
    let layout = named(&list_key_labels(&stores, false).unwrap())
        .into_iter()
        .find(|(_, n)| n.starts_with("Onishi"))
        .unwrap()
        .0;
    let chosen = format!(r#"{{"language": "pack:{language}", "theme": "pack:{theme_id}"}}"#);
    std::fs::write(dir.path().join("config.json"), chosen).unwrap();
    spoil(dir.path(), how);
    let rig = crate::rig::start_in(cx, dir, crate::wire::Plug::new());
    rig.connect(cx);
    cx.update(|cx| {
        let editor = app_state(cx).editor.clone();
        editor.update(cx, |editor, cx| editor.set_keyboard_layout(&layout, cx));
    });
    rig.frame(cx);

    let kept = |cx: &mut TestAppContext| {
        assert_eq!(config(cx, "language"), format!("pack:{language}"), "{how:?}");
        assert_eq!(config(cx, "theme"), format!("pack:{theme_id}"), "{how:?}");
    };
    kept(cx);
    // What is in effect is what the selects name.
    assert_eq!(rig.label(cx, "disconnect-button"), "Disconnect");
    for (select, shown) in [("language-select", "English"), ("layout-select", "QWERTY")] {
        assert_eq!(rig.find(cx, select).value(), Some(shown), "{how:?} {select}");
    }
    let system = translated(cx, "theme.system");
    assert_eq!(rig.find(cx, "theme-select").value(), Some(system.as_str()), "{how:?}");
    for (banner, folder) in
        ["list-error-language", "list-error-theme", "list-error-key-labels"].into_iter().zip(LISTS)
    {
        // The file is named as the system writes paths.
        let text = rig.label(cx, banner).replace(std::path::MAIN_SEPARATOR, "/");
        assert!(text.contains(folder) && text.starts_with("Error: "), "{how:?} {text}");
    }
    let close = ElementId::NamedChild(Arc::new(name("list-error-theme")), "close".into());
    rig.click(cx, close);
    assert!(!rig.exists(cx, "list-error-theme") && rig.exists(cx, "list-error-language"));

    for (button, window, row) in [
        ("quick-settings-language", "language-packs", Some("language-packs-row-builtin:en")),
        ("quick-settings-theme", "theme-packs", None),
        ("quick-settings-key-labels", "key-labels", Some("key-labels-row-qwerty")),
    ] {
        rig.click(cx, "quick-edit-button");
        rig.click(cx, name(button));
        wait_for(&rig, cx, &format!("{window}-unreadable"));
        if let Some(row) = row {
            wait_for(&rig, cx, row);
        }
        // An order written from such a list would replace it.
        let sort = rig.find(cx, name(&format!("{window}-sort-button")));
        assert_eq!(sort.disabled(), Some(true), "{how:?} {window}");
        rig.press(cx, "escape");
        rig.click(cx, "quick-edit-button");
    }
    kept(cx);
    for folder in LISTS {
        assert_eq!(files_of(rig.user_data(), folder), ["index.json"], "{how:?} {folder}");
    }

    // An import over a damaged list keeps a copy of it and starts a new one;
    // over one that cannot be read it saves nothing and says so.
    open(&rig, cx, "quick-settings-language", "language-packs");
    let pack = sample("i18n/i18n-packs-Japanese_-_京言葉.json");
    import(&rig, cx, "language-packs", vec![pack]);
    match how {
        Unusable::Damaged => {
            rig.wait(cx, "the new list", |rig, cx| !rig.exists(cx, "language-packs-unreadable"));
            let files = files_of(rig.user_data(), "sync/i18n");
            assert!(files.len() == 2 && files[1].starts_with("index.json.corrupt-"), "{files:?}");
            assert!(!rig.exists(cx, "list-error-language"));
        }
        Unusable::Unreadable => {
            wait_for(&rig, cx, "language-packs-error");
            assert!(rig.exists(cx, "language-packs-unreadable"));
            assert_eq!(files_of(rig.user_data(), "sync/i18n"), ["index.json"]);
            // The one imported now was chosen by nothing.
            kept(cx);
        }
    }
}

#[gpui_kit::test]
fn damaged_lists_keep_what_is_chosen_and_are_told(cx: &mut TestAppContext) {
    start_over_unusable_lists(cx, Unusable::Damaged);
}

#[gpui_kit::test]
fn unreadable_lists_keep_what_is_chosen_and_are_told(cx: &mut TestAppContext) {
    start_over_unusable_lists(cx, Unusable::Unreadable);
}

#[gpui_kit::test]
fn theme_packs_are_imported_chosen_and_deleted(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    open(&rig, cx, "quick-settings-theme", "theme-packs");
    rig.click(cx, "theme-packs-builtin-dark");
    assert_eq!(config(cx, "theme"), "dark");

    let invalid = file(&rig, "invalid.json", r#"{"name":"Broken","version":"0.1.0","colors":{}}"#);
    import(&rig, cx, "theme-packs", vec![invalid]);
    wait_for(&rig, cx, "theme-packs-error");
    let error = rig.label(cx, "theme-packs-error");
    assert!(error.contains("invalid.json") && error.contains("colorScheme"), "{error}");
    assert!(themes(cx).is_empty());
    assert_eq!(config(cx, "theme"), "dark");

    import(&rig, cx, "theme-packs", vec![sample("themes/kanagawa-wave.json")]);
    rig.wait(cx, "the pack", |_, cx| themes(cx).len() == 1);
    let id = themes(cx)[0].0.clone();
    wait_for(&rig, cx, &format!("theme-packs-row-{id}"));
    assert_eq!(config(cx, "theme"), format!("pack:{id}"));
    cx.update(|cx| assert!(matches!(theme::selection(cx), ThemeSelection::Pack { .. })));
    assert!(!rig.exists(cx, "theme-packs-error"));

    let exported = rig.user_data().join("theme.json");
    rig.click(cx, name(&format!("theme-packs-export-{id}")));
    rig.save_as(cx, exported.clone());
    rig.wait(cx, "the export", |_, _| exported.is_file());

    rig.click(cx, name(&format!("theme-packs-delete-{id}")));
    rig.click(cx, name(&format!("theme-packs-cancel-delete-{id}")));
    assert_eq!(themes(cx).len(), 1);
    rig.click(cx, name(&format!("theme-packs-delete-{id}")));
    rig.click(cx, name(&format!("theme-packs-confirm-delete-{id}")));
    rig.wait(cx, "the delete", |rig, cx| !rig.exists(cx, name(&format!("theme-packs-row-{id}"))));
    assert_eq!(config(cx, "theme"), "system");
    cx.update(|cx| assert_eq!(theme::selection(cx), &ThemeSelection::System));
}

#[gpui_kit::test]
fn key_labels_are_imported_sorted_dragged_and_renamed(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    let calls: Arc<Mutex<Vec<(&'static str, bool)>>> = Arc::default();
    let seen = Arc::clone(&calls);
    let executor = cx.executor();
    cx.update(|cx| {
        let layouts = app_state(cx).layouts.clone();
        layouts.update(cx, |layouts, _| {
            layouts.watch_files(Arc::new(move |what| {
                seen.lock().unwrap().push((what, executor.is_main_thread()));
            }));
        });
    });
    open(&rig, cx, "quick-settings-key-labels", "key-labels");
    wait_for(&rig, cx, "key-labels-row-qwerty");
    assert!(!rig.exists(cx, "key-labels-delete-qwerty"));

    let bad = file(&rig, "bad.json", r#"{"name":"No map"}"#);
    let files = vec![sample("key-labels/onishi.json"), sample("key-labels/astarte.json"), bad];
    import(&rig, cx, "key-labels", files);
    wait_for(&rig, cx, "key-labels-error");
    let error = rig.label(cx, "key-labels-error");
    assert!(error.contains("bad.json"), "{error}");
    rig.wait(cx, "the labels", |_, cx| labels(cx).len() == 3);

    let names = |cx: &mut TestAppContext| labels(cx).into_iter().map(|(_, n)| n).collect::<Vec<_>>();
    let sorted = |cx: &mut TestAppContext, want: [&str; 3]| {
        rig.wait(cx, "the order", |_, cx| {
            let got = names(cx);
            got.iter().zip(want).all(|(got, want)| got.starts_with(want))
        });
    };
    rig.click(cx, "key-labels-sort-button");
    sorted(cx, ["Astarte", "Onishi", "QWERTY"]);
    rig.click(cx, "key-labels-sort-button");
    sorted(cx, ["QWERTY", "Onishi", "Astarte"]);

    // The last row is dragged onto the first.
    let id_of = |cx: &mut TestAppContext, want: &str| {
        labels(cx).into_iter().find(|(_, n)| n.starts_with(want)).unwrap().0
    };
    let (astarte, onishi) = (id_of(cx, "Astarte"), id_of(cx, "Onishi"));
    let grip = |id: &str| name(&format!("key-labels-grip-{id}"));
    let from = rig.find(cx, grip(&astarte)).bounds().center();
    let to = rig.find(cx, grip("qwerty")).bounds().center();
    rig.with(cx, |window, cx| window.drag(from, point(to.x, to.y + px(2.)), cx));
    rig.frame(cx);
    sorted(cx, ["Astarte", "QWERTY", "Onishi"]);
    let button = rig.label(cx, "key-labels-sort-button");
    assert_eq!(button, translated(cx, "common.sortByName"));

    rig.click(cx, name(&format!("key-labels-name-{onishi}")));
    replace_text(&rig, cx, "Mine");
    rig.wait(cx, "the new name", |_, cx| names(cx).iter().any(|n| n == "Mine"));
    // A name that is taken is refused, and said.
    rig.click(cx, name(&format!("key-labels-name-{onishi}")));
    replace_text(&rig, cx, "QWERTY");
    wait_for(&rig, cx, "key-labels-error");
    assert_eq!(rig.label(cx, "key-labels-error"), translated(cx, "keyLabels.errorDuplicate"));
    assert!(names(cx).iter().any(|n| n == "Mine"));

    // What is typed when the window is closed is kept.
    rig.click(cx, name(&format!("key-labels-name-{astarte}")));
    rig.press(cx, "secondary-a");
    rig.type_text(cx, "Kept");
    rig.click(cx, "key-labels-modal-close");
    rig.wait(cx, "the name", |_, cx| names(cx).iter().any(|n| n == "Kept"));

    // The one the keyboard shows is deleted: the legends go back.
    cx.update(|cx| {
        let editor = app_state(cx).editor.clone();
        editor.update(cx, |editor, cx| editor.set_keyboard_layout(&onishi, cx));
    });
    rig.frame(cx);
    open(&rig, cx, "quick-settings-key-labels", "key-labels");
    wait_for(&rig, cx, &format!("key-labels-row-{onishi}"));
    rig.click(cx, name(&format!("key-labels-delete-{onishi}")));
    rig.click(cx, name(&format!("key-labels-confirm-delete-{onishi}")));
    rig.wait(cx, "the delete", |rig, cx| !rig.exists(cx, name(&format!("key-labels-row-{onishi}"))));
    cx.update(|cx| {
        let labels = app_state(cx).labels.clone();
        assert!(labels.update(cx, |labels, _| labels.pack(&onishi)).is_none());
    });
    rig.click(cx, "key-labels-modal-close");
    assert!(rig.exists(cx, "primary-pane"));

    let calls = calls.lock().unwrap().clone();
    for what in ["list", "import", "store"] {
        assert!(calls.iter().any(|(w, _)| *w == what), "{what}: {calls:?}");
    }
    assert!(calls.iter().all(|(_, main)| !main), "{calls:?}");
}

#[gpui_kit::test]
fn a_window_opens_from_anywhere_and_pull_says_why_not(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    // What the Settings window calls.
    rig.with(cx, pipette_ui::screens::open_theme_packs);
    wait_for(&rig, cx, "theme-packs-list");
    rig.click(cx, "theme-packs-pull-button");
    wait_for(&rig, cx, "theme-packs-error");
    assert_eq!(rig.label(cx, "theme-packs-error"), translated(cx, "sync.pullError.unauthenticated"));
    rig.press(cx, "escape");
    assert!(!rig.exists(cx, "theme-packs-modal"));
    rig.with(cx, pipette_ui::screens::open_language_packs);
    wait_for(&rig, cx, "language-packs-list");
    // It closes with the screen it was opened on.
    cx.update(|cx| {
        let session = app_state(cx).session.read(cx).handle().clone();
        let device = app_state(cx).session.read(cx).snapshot().devices.first().cloned();
        drop(session.connect(device.unwrap()));
    });
    rig.wait(cx, "the keymap", |rig, cx| rig.exists(cx, "primary-pane"));
    assert!(!rig.exists(cx, "language-packs-modal"));
}

#[gpui_kit::test]
fn the_settings_window_opens_the_pack_windows_over_it(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    wait_for(&rig, cx, "settings-button");
    rig.click(cx, "settings-button");
    for (button, window) in [
        ("settings-language-packs-button", "language-packs"),
        ("settings-key-labels-button", "key-labels"),
        ("settings-theme-packs-button", "theme-packs"),
    ] {
        wait_for(&rig, cx, button);
        rig.click(cx, name(button));
        wait_for(&rig, cx, &format!("{window}-list"));
        rig.press(cx, "escape");
        assert!(!rig.exists(cx, name(&format!("{window}-list"))), "{window}");
        // The Settings window is still under it.
        assert!(rig.exists(cx, "settings-close"), "{window}");
    }
}

/// Gives the virtual keyboard's settings the layout `id`.
fn choose_layout(cx: &mut TestAppContext, id: &str) {
    let id = id.to_owned();
    cx.update(|cx| {
        let editor = app_state(cx).editor.clone();
        editor.update(cx, |editor, cx| editor.set_keyboard_layout(&id, cx));
    });
    cx.run_until_parked();
}

fn layout(rig: &Rig, cx: &mut TestAppContext) -> String {
    let settings = rig.snapshot(cx).settings.clone().expect("the keyboard's settings");
    settings.prefs.keyboard_layout.to_string_lossy().into_owned()
}

fn disconnect(rig: &Rig, cx: &mut TestAppContext) {
    rig.click(cx, "disconnect-button");
    rig.wait(cx, "the device list", |rig, cx| rig.exists(cx, ("device-button", 0usize)));
}

#[gpui_kit::test]
fn a_label_that_is_not_installed_is_told_once_on_connect(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    let stores = stores(cx);
    pipette_keyboard_stores::import_key_label_files(&stores, &[sample("key-labels/onishi.json")]);
    let onishi = labels(cx).into_iter().find(|(_, n)| n.starts_with("Onishi")).unwrap().0;
    choose_layout(cx, &onishi);
    rig.wait(cx, "the layout", |rig, cx| layout(rig, cx) == onishi);
    // Installed: nothing is said.
    disconnect(&rig, cx);
    rig.connect(cx);
    assert!(!rig.exists(cx, "missing-key-label-dialog"));

    pipette_keyboard_stores::delete_key_label(&stores, &onishi.as_str().into()).unwrap();
    disconnect(&rig, cx);
    rig.connect(cx);
    wait_for(&rig, cx, "missing-key-label-dialog");
    // The deleted entry still says what it was called.
    assert_eq!(layout(&rig, cx), onishi);
    rig.click(cx, "missing-key-label-close-button");
    assert!(!rig.exists(cx, "missing-key-label-dialog"));
    rig.wait(cx, "QWERTY", |rig, cx| layout(rig, cx) == "qwerty");

    // Chosen again, it is not told twice in one run.
    choose_layout(cx, &onishi);
    disconnect(&rig, cx);
    rig.connect(cx);
    assert!(!rig.exists(cx, "missing-key-label-dialog"));
    assert_eq!(layout(&rig, cx), onishi);
}

#[gpui_kit::test]
fn a_label_list_that_cannot_be_used_says_nothing_about_the_label(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    choose_layout(cx, "not-installed");
    rig.wait(cx, "the layout", |rig, cx| layout(rig, cx) == "not-installed");
    disconnect(&rig, cx);
    let index = rig.user_data().join("sync/key-labels/index.json");
    std::fs::write(index, "not json").unwrap();
    rig.connect(cx);
    assert!(!rig.exists(cx, "missing-key-label-dialog"));
    assert_eq!(layout(&rig, cx), "not-installed");
}

/// A choice that arrives while the notice is open, as a sync brings one,
/// closes it and stays.
#[gpui_kit::test]
fn the_notice_of_a_missing_label_goes_with_a_newer_choice(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    rig.connect(cx);
    choose_layout(cx, "not-installed");
    rig.wait(cx, "the layout", |rig, cx| layout(rig, cx) == "not-installed");
    disconnect(&rig, cx);
    rig.connect(cx);
    wait_for(&rig, cx, "missing-key-label-dialog");

    choose_layout(cx, "colemak");
    rig.wait(cx, "the choice", |rig, cx| layout(rig, cx) == "colemak");
    assert!(!rig.exists(cx, "missing-key-label-dialog"));
    assert_eq!(layout(&rig, cx), "colemak");
}
