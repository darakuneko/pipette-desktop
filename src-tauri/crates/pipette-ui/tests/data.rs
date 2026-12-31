// SPDX-License-Identifier: GPL-2.0-or-later
//! The Data window: the steps recorded from the React window, replayed on it,
//! with a stand-in for the owner.

#![allow(clippy::unwrap_used)] // a recording that does not read fails the test

mod common;
mod picker_support;

use std::cell::RefCell;

use gpui_kit::prelude::*;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{App, ElementId, Entity, TestAppContext, Window};
use picker_support::{Fixture, Shown, show};
use pipette_ui::data::model::{CloudTarget, Keyboard, NavPath, Scan};
use pipette_ui::data::{
    Content, DataAnswer, DataDialog, DataEvent, DataProps, DataRequest, FavoriteRow, Features, SaveFormat,
    SaveRow, TrashRow,
};
use pipette_ui::picker::entries::EntryKind;
use serde_json::{Value, json};

type Ui = Fixture<Shown<DataDialog, DataEvent>>;

fn goldens() -> Vec<Value> {
    serde_json::from_str(include_str!("fixtures/data.json")).unwrap()
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn flag(value: &Value) -> bool {
    value.as_bool().unwrap_or(false)
}

fn keyboards(value: &Value) -> Vec<Keyboard> {
    list(value).iter().map(|k| Keyboard { uid: text(&k["uid"]), name: text(&k["name"]) }).collect()
}

fn scan(value: &Value) -> Option<Scan> {
    value.is_object().then(|| Scan {
        keyboards: list(&value["keyboards"]).iter().map(text).collect(),
        names: value["keyboardNames"]
            .as_object()
            .map(|names| names.iter().map(|(uid, name)| (uid.clone(), text(name))).collect())
            .unwrap_or_default(),
        favorites: !list(&value["favorites"]).is_empty(),
        i18n_packs: !list(&value["i18nPacks"]).is_empty() || flag(&value["hasI18nData"]),
        theme_packs: !list(&value["themePacks"]).is_empty() || flag(&value["hasThemesData"]),
        key_labels: flag(&value["keyLabels"]),
        typing_test_texts: flag(&value["typingTestTexts"]),
        undecryptable: list(&value["undecryptable"])
            .iter()
            .map(|file| {
                let label = file["syncUnit"].as_str().unwrap_or_else(|| file["fileName"].as_str().unwrap());
                (text(&file["fileId"]), label.to_owned())
            })
            .collect(),
    })
}

/// The content the owner gives for `path`, from the case's stores.
fn content(path: &NavPath, stores: &Value) -> Content {
    let date = "2026-01-02 03:04:05".to_owned();
    match path {
        NavPath::Favorites(kind) => Content::Favorites {
            kind: *kind,
            entries: list(&stores["favorites"])
                .iter()
                .map(|f| FavoriteRow { id: text(&f["id"]), label: text(&f["label"]), date: date.clone() })
                .collect(),
        },
        NavPath::Keyboard { uid, .. } => Content::Saves {
            uid: uid.clone(),
            entries: Some(
                list(&stores["saves"])
                    .iter()
                    .map(|s| SaveRow {
                        id: text(&s["id"]),
                        label: text(&s["label"]),
                        date: date.clone(),
                        version: s["vilVersion"].as_u64().map(|v| u32::try_from(v).unwrap()),
                    })
                    .collect(),
            ),
        },
        NavPath::Trash => match stores["trashError"].as_str() {
            Some(error) => Content::Trash { entries: None, error: Some(error.to_owned()) },
            None => Content::Trash {
                entries: Some(
                    list(&stores["trash"])
                        .iter()
                        .map(|f| TrashRow {
                            id: text(&f["fileId"]),
                            label: f["syncUnit"]
                                .as_str()
                                .map_or_else(|| text(&f["originalName"]), str::to_owned),
                            updated: "1970-01-01 00:00".to_owned(),
                            expires: "1970-01-01 00:00".to_owned(),
                            restorable: flag(&f["restorable"]),
                        })
                        .collect(),
                ),
                error: None,
            },
        },
        NavPath::Application | NavPath::CloudData => Content::None,
    }
}

thread_local! {
    static PROPS: RefCell<Option<DataProps>> = const { RefCell::new(None) };
}

fn open(cx: &mut TestAppContext, props: DataProps) -> Ui {
    PROPS.with_borrow_mut(|next| *next = Some(props));
    show(cx, (1200., 1400.), |_: &mut Window, cx: &mut App| -> Entity<DataDialog> {
        let props = PROPS.with_borrow_mut(Option::take).expect("the props of the window");
        cx.new(|_| DataDialog::new(props))
    })
}

fn set_props(ui: &Ui, cx: &mut TestAppContext, props: DataProps) {
    ui.change(cx, |view, window, cx| view.set_props(props, window, cx));
}

fn kind_of(name: &str) -> EntryKind {
    match name {
        "tapDance" => EntryKind::TapDance,
        "macro" => EntryKind::Macro,
        "combo" => EntryKind::Combo,
        "keyOverride" => EntryKind::KeyOverride,
        _ => EntryKind::AltRepeatKey,
    }
}

fn kind_name(kind: EntryKind) -> &'static str {
    pipette_ui::data::model::kind_name(kind)
}

/// The calls the React window made for `request`.
fn calls_of(request: &DataRequest) -> Value {
    match request {
        DataRequest::RenameFavorite { kind, id, label } => {
            json!(["favoriteRename", kind_name(*kind), id, label])
        }
        DataRequest::DeleteFavorite { kind, id } => json!(["favoriteDelete", kind_name(*kind), id]),
        DataRequest::ExportFavorite { kind, id } => json!(["favoriteExport", kind_name(*kind), id]),
        DataRequest::ExportFavorites(kind) => json!(["favoriteExport", kind_name(*kind)]),
        DataRequest::ImportFavorites(_) => json!(["favoriteImport"]),
        DataRequest::DeleteSave { uid, id } => json!(["saveDelete", uid, id]),
        DataRequest::ExportSave { uid, id, format } => json!(["saveExport", uid, id, format!("{format:?}")]),
        DataRequest::DeleteKeyboard(uid) => json!(["resetKeyboard", uid]),
        DataRequest::ResetCloud(target) => {
            let mut targets = json!({ "keyboards": false, "favorites": false });
            targets[target.id()] = json!(true);
            json!(["resetSync", targets])
        }
        DataRequest::DeleteCloudFile(id) => json!(["deleteFiles", [id]]),
        DataRequest::RestoreTrash(id) => json!(["restoreTrash", id]),
        DataRequest::DeleteTrash(id) => json!(["deleteTrash", [id]]),
        DataRequest::ImportData => json!(["importData"]),
        DataRequest::ExportData => json!(["exportData"]),
        DataRequest::ResetAppSettings => {
            json!(["resetLocal", { "keyboards": false, "favorites": false, "appSettings": true }])
        }
    }
}

/// The owner of a case: it does each request as the recording's stand-ins did.
struct Owner {
    stores: Value,
    props: DataProps,
}

impl Owner {
    fn answer_of(&self, request: &DataRequest) -> DataAnswer {
        let answer = &self.stores["answer"];
        let failed = !flag(&answer["success"]);
        let error = answer["error"].as_str().map(str::to_owned);
        match request {
            DataRequest::ImportFavorites(_) => {
                if failed {
                    DataAnswer::Imported((error.as_deref() != Some("cancelled")).then_some((0, 0)))
                } else {
                    let count = |key: &str| usize::try_from(answer[key].as_u64().unwrap_or(0)).unwrap();
                    DataAnswer::Imported(Some((count("imported"), count("skipped"))))
                }
            }
            DataRequest::ImportData => DataAnswer::DataImported(if flag(&answer["cancelled"]) {
                None
            } else if failed {
                Some(Err(error.unwrap_or_default()))
            } else {
                Some(Ok(()))
            }),
            DataRequest::DeleteTrash(id) if list(&answer["skipped"]).iter().any(|s| s == id.as_str()) => {
                DataAnswer::Done(Err(Some("sync.trash.notFound".to_owned())))
            }
            _ if failed => DataAnswer::Done(Err(error)),
            _ => DataAnswer::Done(Ok(())),
        }
    }

    /// Does what the window asks until it asks nothing more, and returns the
    /// calls that stands for.
    fn serve(&mut self, ui: &Ui, cx: &mut TestAppContext) -> Vec<Value> {
        let mut calls = Vec::new();
        loop {
            let events = ui.take(cx);
            if events.is_empty() {
                return calls;
            }
            for event in events {
                match event {
                    DataEvent::Close => calls.push(json!(["close"])),
                    DataEvent::ScanSync => calls.push(json!(["scan"])),
                    DataEvent::Open(path) => {
                        if path == NavPath::Trash {
                            calls.push(json!(["listTrash"]));
                        }
                        self.props.content = content(&path, &self.stores);
                        set_props(ui, cx, self.props.clone());
                    }
                    DataEvent::DownloadKeyboard(uid) => {
                        calls.push(json!(["syncExecute", "download", { "keyboard": uid }]));
                        let brought = &self.stores["downloads"];
                        if brought.is_object() {
                            let keyboard =
                                Keyboard { uid: text(&brought["uid"]), name: text(&brought["name"]) };
                            self.props.stored.push(keyboard.clone());
                            set_props(ui, cx, self.props.clone());
                            let path = NavPath::Keyboard { uid: keyboard.uid, name: keyboard.name };
                            ui.change(cx, |view, _, cx| view.open(path, cx));
                        } else {
                            let error = "Downloaded data not found locally".to_owned();
                            self.props.download_errors.push((uid, error));
                            set_props(ui, cx, self.props.clone());
                        }
                    }
                    DataEvent::Request { number, request } => {
                        calls.push(calls_of(&request));
                        let answer = self.answer_of(&request);
                        // The stand-in's reset of the app settings was
                        // followed by reading the sign-in again.
                        if request == DataRequest::ResetAppSettings && answer == DataAnswer::Done(Ok(())) {
                            calls.push(json!(["resetAfterAppSettings"]));
                        }
                        ui.change(cx, |view, _, cx| view.answer(number, answer, cx));
                    }
                }
            }
        }
    }
}

/// The ids in this window of a test id of the React window, in the order the
/// entries are listed: a saved entry's parts carry the entry's id here.
fn element_ids(test_id: &str, stores: &Value) -> Vec<String> {
    let of_each = |key: &str| {
        list(&stores[key]).iter().map(|entry| format!("{test_id}-{}", text(&entry["id"]))).collect()
    };
    let whole_page = ["data-modal-fav-empty", "data-modal-fav-import", "data-modal-fav-export-all"];
    if test_id.starts_with("data-modal-fav-") && !whole_page.iter().any(|id| test_id.starts_with(id)) {
        return of_each("favorites");
    }
    if test_id.starts_with("layout-store-") {
        return of_each("saves");
    }
    vec![test_id.to_owned()]
}

/// The elements compared; the others are containers.
fn compared(test_id: &str) -> bool {
    let containers = [
        "data-modal",
        "data-nav-tree",
        "data-modal-fav-list",
        "data-modal-fav-entry",
        "kb-saves-list",
        "layout-store-entry",
        "cloud-data-content",
        "cloud-data-undecryptable",
        "trash-content",
        "local-tab-content",
    ];
    !containers.contains(&test_id)
}

fn without_marks(text: &str) -> String {
    text.chars().filter(|c| !matches!(c, '\u{25B6}' | '\u{25BC}' | ' ')).collect()
}

fn find_id(ui: &Ui, cx: &mut TestAppContext, id: &str) -> Option<(Option<String>, Option<bool>)> {
    let id = ElementId::Name(id.to_owned().into());
    ui.with(cx, |window, _| {
        window.try_find(id).map(|found| (found.label().map(str::to_owned), found.disabled()))
    })
}

#[gpui_kit::test]
fn the_window_does_what_the_react_one_did(cx: &mut TestAppContext) {
    let cases = goldens();
    let mut all: Vec<String> = cases
        .iter()
        .flat_map(|case| list(&case["steps"]))
        .flat_map(|step| list(&step["shown"]))
        .map(|shown| text(&shown[0]))
        .filter(|id| compared(id))
        .collect();
    all.sort();
    all.dedup();
    for case in &cases {
        let name = text(&case["name"]);
        let stores = case["backend"].clone();
        let props = DataProps {
            stored: keyboards(&stores["stored"]),
            sync_enabled: flag(&case["sync"]),
            scan: flag(&case["sync"]).then(|| scan(&stores["scan"])).flatten(),
            features: Features { pdf_export: true },
            ..DataProps::default()
        };
        let mut owner = Owner { stores: stores.clone(), props: props.clone() };
        let ui = open(cx, props);
        for (at_step, step) in list(&case["steps"]).iter().enumerate() {
            let at = format!("{name} step {at_step}: {}", step["step"]);
            // The owner scans once when sync is on.
            let mut calls =
                if at_step == 0 && flag(&case["sync"]) { vec![json!(["scan"])] } else { Vec::new() };
            if let Some(action) = step["step"].as_array() {
                let kind = action[0].as_str().unwrap();
                let id = element_ids(action[1].as_str().unwrap(), &stores).remove(0);
                ui.press_id(cx, &id);
                if kind != "click" {
                    ui.press(cx, "ctrl-a");
                    ui.type_text(cx, action[2].as_str().unwrap());
                    ui.press(cx, if kind == "escape" { "escape" } else { "enter" });
                }
            }
            calls.extend(owner.serve(&ui, cx));
            assert_eq!(Value::Array(calls), step["calls"], "{at}: calls");
            for test_id in &all {
                let found = element_ids(test_id, &stores).iter().find_map(|id| find_id(&ui, cx, id));
                let Some(recorded) = list(&step["shown"]).iter().find(|shown| text(&shown[0]) == *test_id)
                else {
                    assert!(found.is_none(), "{at}: {test_id} is shown and was not recorded");
                    continue;
                };
                let (label, disabled) = found.unwrap_or_else(|| panic!("{at}: {test_id} is missing"));
                // The typing records have no page in this app.
                if disabled.is_some() && test_id != "nav-local-typing" {
                    assert_eq!(
                        disabled == Some(true),
                        flag(&recorded[1]["disabled"]),
                        "{at}: {test_id} disabled"
                    );
                }
                if let (Some(recorded), Some(label)) = (recorded[1]["text"].as_str(), label)
                    && !recorded.is_empty()
                {
                    let mut recorded = without_marks(recorded);
                    // The breadcrumb's name ends with the keyboard's uid.
                    if test_id == "data-nav-breadcrumb"
                        && let Some(NavPath::Keyboard { uid, .. }) =
                            ui.view(cx).read_with(cx, |view, _| view.path().cloned())
                    {
                        recorded = recorded.strip_suffix(&uid).unwrap().to_owned();
                    }
                    assert_eq!(without_marks(&label), recorded, "{at}: {test_id} text");
                }
            }
        }
    }
}

fn props_with(content: Content) -> DataProps {
    DataProps { content, ..DataProps::default() }
}

fn saves(uid: &str) -> Content {
    let row =
        SaveRow { id: "s1".to_owned(), label: "Daily".to_owned(), date: "d".to_owned(), version: Some(2) };
    Content::Saves { uid: uid.to_owned(), entries: Some(vec![row]) }
}

fn keyboard_page() -> NavPath {
    NavPath::Keyboard { uid: "a".to_owned(), name: "Alpha".to_owned() }
}

fn requests(ui: &Ui, cx: &mut TestAppContext) -> Vec<(u64, DataRequest)> {
    ui.take(cx)
        .into_iter()
        .filter_map(|event| match event {
            DataEvent::Request { number, request } => Some((number, request)),
            _ => None,
        })
        .collect()
}

#[gpui_kit::test]
fn a_delete_takes_two_presses_and_is_asked_once(cx: &mut TestAppContext) {
    let ui = open(cx, props_with(saves("a")));
    ui.change(cx, |view, _, cx| view.open(keyboard_page(), cx));
    ui.press_id(cx, "kb-saves-delete-all");
    assert!(requests(&ui, cx).is_empty());
    ui.press_id(cx, "kb-saves-delete-all-confirm");
    ui.press_id(cx, "kb-saves-delete-all-confirm");
    let sent = requests(&ui, cx);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].1, DataRequest::DeleteKeyboard("a".to_owned()));
    // While it runs nothing else is asked of the page.
    ui.press_id(cx, "layout-store-entry-export-vil-s1");
    assert!(requests(&ui, cx).is_empty());
}

#[gpui_kit::test]
fn an_answer_of_a_page_left_behind_changes_nothing(cx: &mut TestAppContext) {
    let ui = open(cx, props_with(saves("a")));
    ui.change(cx, |view, _, cx| view.open(keyboard_page(), cx));
    ui.press_id(cx, "kb-saves-delete-all");
    ui.press_id(cx, "kb-saves-delete-all-confirm");
    let number = requests(&ui, cx)[0].0;
    ui.change(cx, |view, _, cx| view.open(NavPath::CloudData, cx));
    ui.change(cx, |view, _, cx| view.open(keyboard_page(), cx));
    ui.change(cx, |view, _, cx| view.answer(number, DataAnswer::Done(Ok(())), cx));
    assert_eq!(ui.view(cx).read_with(cx, |view, _| view.path().cloned()), Some(keyboard_page()));
}

#[gpui_kit::test]
fn a_confirmation_goes_with_its_row(cx: &mut TestAppContext) {
    let ui = open(cx, props_with(saves("a")));
    ui.change(cx, |view, _, cx| view.open(keyboard_page(), cx));
    ui.press_id(cx, "layout-store-delete-btn-s1");
    let empty = Content::Saves { uid: "a".to_owned(), entries: Some(Vec::new()) };
    set_props(&ui, cx, props_with(empty));
    set_props(&ui, cx, props_with(saves("a")));
    assert!(!ui.has(cx, "layout-store-delete-confirm-s1"));
    assert!(ui.has(cx, "layout-store-delete-btn-s1"));
}

#[gpui_kit::test]
fn the_window_stays_while_the_apps_data_moves(cx: &mut TestAppContext) {
    let ui = open(cx, props_with(Content::None));
    ui.change(cx, |view, _, cx| view.open(NavPath::Application, cx));
    ui.press_id(cx, "local-data-import");
    let number = requests(&ui, cx)[0].0;
    assert!(!ui.has(cx, "data-modal-close"));
    ui.press(cx, "escape");
    assert!(!ui.take(cx).contains(&DataEvent::Close));
    ui.press_id(cx, "local-data-export");
    ui.press_id(cx, "app-reset-btn");
    assert!(requests(&ui, cx).is_empty());
    ui.change(cx, |view, _, cx| view.answer(number, DataAnswer::DataImported(None), cx));
    assert!(ui.has(cx, "data-modal-close"));
}

#[gpui_kit::test]
fn what_the_app_cannot_write_is_disabled(cx: &mut TestAppContext) {
    let ui = open(cx, props_with(saves("a")));
    ui.change(cx, |view, _, cx| view.open(keyboard_page(), cx));
    ui.press_id(cx, "layout-store-entry-export-pdf-s1");
    ui.press_id(cx, "layout-store-entry-export-keymap-c-s1");
    let sent: Vec<DataRequest> = requests(&ui, cx).into_iter().map(|(_, request)| request).collect();
    assert_eq!(
        sent,
        vec![DataRequest::ExportSave {
            uid: "a".to_owned(),
            id: "s1".to_owned(),
            format: SaveFormat::KeymapC
        }]
    );
}

#[test]
fn a_reset_of_drive_data_names_its_kind() {
    assert_eq!(CloudTarget::TypingTestTexts.id(), "typingTestTexts");
    assert_eq!(kind_of("combo"), EntryKind::Combo);
}
