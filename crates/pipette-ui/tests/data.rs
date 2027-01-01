// SPDX-License-Identifier: GPL-2.0-or-later
//! The Data window: the steps recorded once from the window of 0.6.x,
//! replayed on it, with a stand-in for the owner.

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
    Content, DataAnswer, DataDialog, DataEvent, DataProps, DataRequest, DayRow, FavoriteRow, Features,
    SaveFormat, SaveRow, TrashRow, TypingImport,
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
        typing_keyboards: list(&value["typingKeyboards"]).iter().map(text).collect(),
    })
}

/// The devices the recording's stand-ins knew, from the cache and from Drive.
const DEVICES: [&str; 2] = ["aaaaaaaabbbbbbbb", "cccccccc11111111"];

fn days(value: &Value) -> Vec<DayRow> {
    list(value)
        .iter()
        .map(|day| DayRow {
            date: text(&day["date"]),
            keystrokes: day["keystrokes"].as_f64().unwrap(),
            active_ms: day["activeMs"].as_f64().unwrap(),
        })
        .collect()
}

fn typing_content(uid: &str, hash: Option<&str>, days: Vec<DayRow>) -> Content {
    Content::Typing {
        uid: uid.to_owned(),
        hash: hash.map(str::to_owned),
        days: Some(days),
        zone: "UTC".to_owned(),
        unlock: "01/02, 12:00 AM".to_owned(),
    }
}

fn typing_keyboards(value: &Value) -> Vec<Keyboard> {
    list(value)
        .iter()
        .map(|k| {
            let uid = text(&k["uid"]);
            let name = Some(text(&k["productName"])).filter(|name| !name.is_empty());
            Keyboard { name: name.unwrap_or_else(|| uid.clone()), uid }
        })
        .collect()
}

/// The content the owner gives for `path`, from the case's stores.
fn content(path: &NavPath, stores: &Value) -> Content {
    let date = "2026-01-02 03:04:05".to_owned();
    match path {
        NavPath::Favorites(kind) => Content::Favorites {
            kind: *kind,
            entries: list(&stores["favorites"])
                .iter()
                .map(|f| FavoriteRow {
                    id: text(&f["id"]),
                    label: text(&f["label"]),
                    date: date.clone(),
                    link: None,
                })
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
                        link: None,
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
        // The recorded cases have no Hub.
        NavPath::Application | NavPath::CloudData | NavPath::Hub { .. } => Content::None,
        NavPath::Typing { uid, .. } => typing_content(uid, None, days(&stores["days"])),
        NavPath::DeviceTyping { uid, hash, .. } => {
            typing_content(uid, Some(hash), days(&stores["remoteDays"]))
        }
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

/// `request` as the recorded calls write it.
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
        DataRequest::DeleteTypingDays { uid, hash: None, dates } => json!(["typingDeleteDays", uid, dates]),
        DataRequest::DeleteTypingDays { uid, hash: Some(hash), dates } => {
            json!(["typingDeleteDevice", uid, hash, dates])
        }
        DataRequest::DeleteAllTyping { uid, hash: None } => json!(["typingDeleteAll", uid]),
        DataRequest::DeleteAllTyping { uid, hash: Some(hash) } => {
            json!(["typingDeleteDevice", uid, hash, "all"])
        }
        DataRequest::ExportTyping { uid, dates } => json!(["typingExport", uid, dates]),
        DataRequest::ImportTyping => json!(["typingImport"]),
        DataRequest::RenamePost { post, title } => json!(["hubRename", post, title]),
        DataRequest::DeletePost(post) => json!(["hubDelete", post]),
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
            DataRequest::ExportTyping { .. } => DataAnswer::TypingExported(
                (!flag(&answer["cancelled"])).then(|| answer["written"].as_u64().unwrap()),
            ),
            DataRequest::ImportTyping => DataAnswer::TypingImported(if flag(&answer["cancelled"]) {
                None
            } else if failed {
                Some(Err(error.unwrap_or_default()))
            } else {
                let result = &answer["result"];
                Some(Ok(TypingImport {
                    imported: result["imported"].as_u64().unwrap(),
                    rejected: list(&result["rejections"]).iter().map(|r| text(&r["reason"])).collect(),
                }))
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
                    DataEvent::FavoritePost { id, .. } => calls.push(json!(["favoritePost", id])),
                    DataEvent::LayoutPost { id, .. } => calls.push(json!(["layoutPost", id])),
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
                    DataEvent::ShowDevices(uid) => {
                        if !self.props.devices.iter().any(|(have, _)| *have == uid) {
                            let hashes = DEVICES.map(str::to_owned).to_vec();
                            self.props.devices.push((uid, hashes));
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

/// The ids in this window that a recorded test id stands for, in the order
/// the entries are listed: a saved entry's parts carry the entry's id here.
fn element_ids(test_id: &str, stores: &Value) -> Vec<String> {
    let of_each = |key: &str| {
        list(&stores[key]).iter().map(|entry| format!("{test_id}-{}", text(&entry["id"]))).collect()
    };
    let whole_page = ["data-modal-fav-empty", "data-modal-fav-import", "data-modal-fav-export-all"];
    if test_id.starts_with("data-modal-fav-") && !whole_page.iter().any(|id| test_id.starts_with(id)) {
        return of_each("favorites");
    }
    if test_id == "typing-select" {
        return vec![test_id.to_owned()];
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
        "typing-list",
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
            typing: typing_keyboards(&stores["typing"]),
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
                let target = action[1].as_str().unwrap();
                let id = if kind == "check" {
                    target.replace("typing-row-", "typing-select-")
                } else {
                    element_ids(target, &stores).remove(0)
                };
                ui.press_id(cx, &id);
                if kind != "click" && kind != "check" {
                    ui.press(cx, "secondary-a");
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
                if disabled.is_some() {
                    assert_eq!(
                        disabled == Some(true),
                        flag(&recorded[1]["disabled"]),
                        "{at}: {test_id} disabled"
                    );
                }
                if let (Some(recorded), Some(label)) = (recorded[1]["text"].as_str(), label)
                    && !recorded.is_empty()
                    // A cross there, an icon with its name here.
                    && test_id != "typing-import-status-dismiss"
                {
                    let mut recorded = without_marks(recorded);
                    // The breadcrumb's name ends with the keyboard's uid.
                    if test_id == "data-nav-breadcrumb"
                        && let Some(uid) = ui
                            .view(cx)
                            .read_with(cx, |view, _| view.path().and_then(NavPath::uid).map(str::to_owned))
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
    let row = SaveRow {
        id: "s1".to_owned(),
        label: "Daily".to_owned(),
        date: "d".to_owned(),
        version: Some(2),
        link: None,
    };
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

fn typing_page() -> NavPath {
    NavPath::Typing { uid: "a".to_owned(), name: "Alpha".to_owned() }
}

fn two_days(newest: f64) -> Vec<DayRow> {
    let day = |date: &str, keystrokes| DayRow { date: date.to_owned(), keystrokes, active_ms: 1. };
    vec![day("2026-01-02", newest), day("2026-01-01", 5.)]
}

/// The window on a keyboard's typing days.
fn open_typing(cx: &mut TestAppContext) -> Ui {
    let ui = open(cx, props_with(typing_content("a", None, two_days(9.))));
    ui.change(cx, |view, _, cx| view.open(typing_page(), cx));
    ui.take(cx);
    ui
}

#[gpui_kit::test]
fn chosen_days_are_given_up_when_the_days_are_read_again(cx: &mut TestAppContext) {
    let ui = open_typing(cx);
    ui.press_id(cx, "typing-select-2026-01-02");
    ui.press_id(cx, "typing-delete-selected");
    assert!(ui.has(cx, "typing-delete-selected-confirm"));
    // The same days change nothing.
    set_props(&ui, cx, props_with(typing_content("a", None, two_days(9.))));
    assert!(ui.has(cx, "typing-delete-selected-confirm"));
    // What was confirmed is not what is listed now.
    set_props(&ui, cx, props_with(typing_content("a", None, two_days(12.))));
    assert!(!ui.has(cx, "typing-delete-selected-confirm"));
    assert_eq!(ui.label_of(cx, "typing-delete-selected").as_deref(), Some("Delete selected (0)"));
    assert!(requests(&ui, cx).is_empty());
}

#[gpui_kit::test]
fn an_import_says_why_files_were_rejected(cx: &mut TestAppContext) {
    let ui = open_typing(cx);
    ui.press_id(cx, "typing-import");
    let sent = requests(&ui, cx);
    let [(number, DataRequest::ImportTyping)] = sent.as_slice() else { panic!("{sent:?}") };
    let number = *number;
    assert_eq!(ui.label_of(cx, "typing-import-status").as_deref(), Some("Importing\u{2026}"));
    let rejected = ["invalid-filename", "live-day-locked", "invalid-filename", "something-new"];
    let import = TypingImport { imported: 2, rejected: rejected.map(str::to_owned).to_vec() };
    ui.change(cx, |view, _, cx| view.answer(number, DataAnswer::TypingImported(Some(Ok(import))), cx));
    let said = ui.label_of(cx, "typing-import-status").unwrap();
    assert!(said.starts_with("Imported 2 day(s)."), "{said}");
    assert!(said.contains("filename does not match the export pattern (\u{d7}2)"), "{said}");
    assert!(said.contains("unlocks at 01/02, 12:00 AM"), "{said}");
    assert!(said.contains("something-new"), "{said}");
}

#[test]
fn a_zone_is_named_with_its_offset() {
    use pipette_ui::data::model::zone_label;
    assert_eq!(zone_label(Some("Asia/Tokyo"), 540), "Asia/Tokyo GMT+9");
    assert_eq!(zone_label(Some("Asia/Kolkata"), 330), "Asia/Kolkata GMT+5:30");
    assert_eq!(zone_label(Some("America/Sao_Paulo"), -180), "America/Sao_Paulo GMT-3");
    assert_eq!(zone_label(Some("Etc/UTC"), 0), "UTC");
    assert_eq!(zone_label(None, 0), "GMT+0");
}

/// A name of one word stays whole beside a question that takes the room.
#[gpui_kit::test]
fn a_target_of_one_word_is_not_broken_by_the_question(cx: &mut TestAppContext) {
    let scan = scan(&json!({"favorites": [1]})).expect("a scan");
    let props = DataProps { sync_enabled: true, scan: Some(scan), ..DataProps::default() };
    let ui = open(cx, props);
    ui.change(cx, |view, _, cx| view.open(NavPath::CloudData, cx));
    ui.press_id(cx, "cloud-data-reset-favorites");
    let name = ui.with(cx, |window, _| window.find("row-label-Favorite").bounds().size.height);
    assert_eq!(name, gpui_kit::px(20.), "one line");
}

/// A file that could not be written or chosen, as without a desktop portal,
/// is told on the page that asked.
#[gpui_kit::test]
fn a_file_that_could_not_be_saved_is_told(cx: &mut TestAppContext) {
    let ui = open(cx, props_with(saves("a")));
    ui.change(cx, |view, _, cx| view.open(keyboard_page(), cx));
    for (button, key) in [
        ("layout-store-entry-export-vil-s1", "Failed to save layout file"),
        ("layout-store-entry-export-keymap-c-s1", "Failed to export keymap.c file"),
    ] {
        ui.press_id(cx, button);
        let number = requests(&ui, cx)[0].0;
        ui.change(cx, |view, _, cx| view.answer(number, DataAnswer::Done(Err(None)), cx));
        assert_eq!(told(&ui, cx, "kb-saves-delete-all-error").as_deref(), Some(key), "{button}");
    }
}

#[gpui_kit::test]
fn a_favorite_file_that_could_not_be_chosen_is_told(cx: &mut TestAppContext) {
    let row = FavoriteRow { id: "f1".into(), label: "One".into(), date: String::new(), link: None };
    let content = Content::Favorites { kind: EntryKind::Macro, entries: vec![row] };
    let ui = open(cx, props_with(content));
    ui.change(cx, |view, _, cx| view.open(NavPath::Favorites(EntryKind::Macro), cx));
    for (button, key) in [
        ("data-modal-fav-import-btn", "Failed to import favorites"),
        ("data-modal-fav-export-all-btn", "Failed to export favorites"),
        ("data-modal-fav-export-entry-btn-f1", "Failed to export favorites"),
    ] {
        ui.press_id(cx, button);
        let number = requests(&ui, cx)[0].0;
        ui.change(cx, |view, _, cx| view.answer(number, DataAnswer::Done(Err(None)), cx));
        assert_eq!(told(&ui, cx, "data-modal-fav-error").as_deref(), Some(key), "{button}");
    }
}

#[gpui_kit::test]
fn a_failed_export_of_the_apps_data_is_told(cx: &mut TestAppContext) {
    let ui = open(cx, props_with(Content::None));
    ui.change(cx, |view, _, cx| view.open(NavPath::Application, cx));
    ui.press_id(cx, "local-data-export");
    let number = requests(&ui, cx)[0].0;
    let failed = DataAnswer::Done(Err(Some("no portal".to_owned())));
    ui.change(cx, |view, _, cx| view.answer(number, failed, cx));
    assert_eq!(told(&ui, cx, "local-data-import-result").as_deref(), Some("Export failed."));
    assert_eq!(told(&ui, cx, "local-data-import-error").as_deref(), Some("no portal"));
    ui.press_id(cx, "local-data-export");
    assert!(!ui.has(cx, "local-data-import-result"), "the next export starts over");
}

fn told(ui: &Ui, cx: &mut TestAppContext, id: &'static str) -> Option<String> {
    ui.with(cx, |window, _| window.find(id).label().map(str::to_owned))
}
