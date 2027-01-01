// SPDX-License-Identifier: GPL-2.0-or-later
//! The Settings window: the steps recorded once from the window of 0.6.x,
//! replayed on it, with a stand-in for the owner.

#![allow(clippy::unwrap_used)] // a recording that does not read fails the test

mod common;
mod picker_support;

use std::cell::RefCell;

use gpui_kit::prelude::*;
use gpui_kit::test::{ElementSnapshot, TestWindowExt as _};
use gpui_kit::{App, ElementId, Entity, ScrollDelta, TestAppContext, Window, point, px};
use picker_support::{Fixture, Shown, show};
use pipette_app_config::{DEFAULTS, Object};
use pipette_ui::components::child_id;
use pipette_ui::settings::model::{Features, McpStatus, ToolsConfig, Write};
use pipette_ui::settings::sync::{
    AccountFailure, ChangeStatus, ChangeStep, DriveLock, LastResult, PasswordFailure, PasswordMode, Progress,
    Secret, StoredPassword, Strength, SyncAnswer, SyncData, SyncForm, SyncRequest, SyncState,
};
use pipette_ui::settings::{Notices, SettingsDialog, SettingsEvent, SettingsProps, SettingsTab};
use serde_json::{Value, json};

type Ui = Fixture<Shown<SettingsDialog, SettingsEvent>>;

fn goldens() -> Value {
    serde_json::from_str(include_str!("fixtures/settings.json")).unwrap()
}

fn props() -> SettingsProps {
    SettingsProps {
        config: ToolsConfig::read(&Object::default()),
        sync: SyncData::default(),
        features: Features { mcp: true, pack_windows: true, update_check: true },
        log_dir: Some("/logs".to_owned()),
        language_name: "English".to_owned(),
        theme: "system".to_owned(),
        theme_pack_name: None,
        layouts: vec![
            ("qwerty".to_owned(), "QWERTY".to_owned()),
            ("abc".to_owned(), "Colemak mine".to_owned()),
        ],
        layouts_known: true,
        mcp: None,
        notices: Notices::Loading,
        app_version: "1.2.3".to_owned(),
    }
}

thread_local! {
    /// The props the next window is built with.
    static PROPS: RefCell<Option<SettingsProps>> = const { RefCell::new(None) };
}

fn build(window: &mut Window, cx: &mut App) -> Entity<SettingsDialog> {
    let props = PROPS.with_borrow_mut(Option::take).expect("the props of the window");
    cx.new(|cx| SettingsDialog::new(props, window, cx))
}

fn open(cx: &mut TestAppContext, props: SettingsProps) -> Ui {
    PROPS.with_borrow_mut(|next| *next = Some(props));
    show(cx, (1200., 1400.), build)
}

fn set_props(ui: &Ui, cx: &mut TestAppContext, props: SettingsProps) {
    ui.change(cx, |view, window, cx| view.set_props(props, window, cx));
}

fn answer(ui: &Ui, cx: &mut TestAppContext, answer: SyncAnswer) {
    ui.change(cx, |view, window, cx| view.answer(answer, window, cx));
}

/// The element a recorded test id stands for.
fn element_id(test_id: &str) -> ElementId {
    let part = |row: &str, name: &str| child_id(&ElementId::Name(row.to_owned().into()), name.to_owned());
    match test_id {
        "settings-mcp-status" => part("settings-mcp-row", "detail"),
        "settings-debug-mode-log-path" => part("settings-debug-mode-row", "detail"),
        _ => match test_id.strip_suffix("-toggle") {
            Some(row) if test_id.starts_with("settings-") => part(&format!("{row}-row"), "toggle"),
            _ => ElementId::Name(test_id.to_owned().into()),
        },
    }
}

fn find(ui: &Ui, cx: &mut TestAppContext, test_id: &str) -> Option<ElementSnapshot> {
    let id = element_id(test_id);
    ui.with(cx, |window, _| window.try_find(id))
}

/// Scrolls the tab until `test_id` shows.
fn reveal(ui: &Ui, cx: &mut TestAppContext, test_id: &str) {
    for _ in 0..40 {
        let found = find(ui, cx, test_id).unwrap_or_else(|| panic!("{test_id} is missing"));
        if found.visible() {
            return;
        }
        let panel = find(ui, cx, "settings-panel").expect("the tab");
        let by = if found.bounds().origin.y < panel.bounds().origin.y { 150. } else { -150. };
        ui.with(cx, |window, cx| {
            window.scroll("settings-panel", ScrollDelta::Pixels(point(px(0.), px(by))), cx);
        });
        ui.frame(cx);
    }
    panic!("{test_id} cannot be scrolled to");
}

fn click(ui: &Ui, cx: &mut TestAppContext, test_id: &str) {
    reveal(ui, cx, test_id);
    let id = element_id(test_id);
    ui.with(cx, |window, cx| window.click(id, cx));
    ui.frame(cx);
}

fn enter(ui: &Ui, cx: &mut TestAppContext, test_id: &str, text: &str) {
    click(ui, cx, test_id);
    ui.press(cx, "secondary-a");
    if text.is_empty() {
        ui.press(cx, "backspace");
    } else {
        ui.type_text(cx, text);
    }
}

fn str_of<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn bool_of(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn state_of(name: &str) -> SyncState {
    match name {
        "pending" => SyncState::Pending,
        "syncing" => SyncState::Syncing,
        "synced" => SyncState::Synced,
        "error" => SyncState::Error,
        "partial" => SyncState::Partial,
        _ => SyncState::None,
    }
}

fn step_of(name: &str) -> ChangeStep {
    match name {
        "locking" => ChangeStep::Locking,
        "reencrypting" => ChangeStep::Reencrypting,
        "committing" => ChangeStep::Committing,
        _ => ChangeStep::Cleanup,
    }
}

fn change_of(value: &Value) -> ChangeStatus {
    let to_new = str_of(value, "target") == Some("new");
    let step = step_of(str_of(value, "step").unwrap_or(""));
    match str_of(value, "kind") {
        Some("inProgress") => ChangeStatus::InProgress {
            to_new,
            step,
            lock_lost: bool_of(value, "lockLost"),
            undecryptable: value["undecryptable"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|file| {
                    (str_of(file, "id").unwrap().to_owned(), str_of(file, "name").unwrap().to_owned())
                })
                .collect(),
        },
        Some("invalid") => ChangeStatus::Invalid,
        Some("keysUnavailable") => ChangeStatus::KeysUnavailable { to_new, step },
        _ => ChangeStatus::None,
    }
}

fn readiness(name: &str) -> &'static str {
    ["unauthenticated", "noPasswordFile", "decryptFailed", "keystoreUnavailable", "remoteCheckFailed"]
        .into_iter()
        .find(|reason| *reason == name)
        .expect("a readiness reason")
}

/// The state the owner of a data case gives.
fn sync_data(case: &Value) -> SyncData {
    let sync = &case["sync"];
    let progress = sync.get("progress").filter(|p| !p.is_null()).map(|p| Progress {
        seq: 1,
        message: str_of(p, "message").map(str::to_owned),
        sync_unit: str_of(p, "syncUnit").map(str::to_owned),
        current: p["current"].as_u64().map(|n| n as u32),
        total: p["total"].as_u64().map(|n| n as u32),
    });
    let last_result = sync.get("lastSyncResult").filter(|r| !r.is_null()).map(|r| LastResult {
        seq: 1,
        message: str_of(r, "message").map(str::to_owned),
        failed_units: r["failedUnits"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|u| u.as_str().map(str::to_owned))
            .collect(),
        time: Some("the time".to_owned()),
    });
    let change = change_of(&case["change"]);
    SyncData {
        authenticated: bool_of(sync, "authenticated"),
        password: match str_of(sync, "passwordStatus") {
            Some("readable") => StoredPassword::Readable,
            Some("decryptFailed") => StoredPassword::DecryptFailed,
            Some("keystoreUnavailable") => StoredPassword::KeystoreUnavailable,
            _ => StoredPassword::NoPasswordFile,
        },
        checking_remote: bool_of(sync, "checkingRemotePassword"),
        has_remote_password: sync["hasRemotePassword"].as_bool(),
        unavailable: bool_of(sync, "syncUnavailable"),
        state: state_of(str_of(sync, "syncStatus").unwrap_or("none")),
        progress,
        last_result,
        readiness: str_of(sync, "syncReadinessReason").map(readiness),
        auto_sync: bool_of(sync, "autoSync"),
        format_update_required: bool_of(case, "formatRequired"),
        hub_enabled: bool_of(case, "hubEnabled"),
        lock: case.get("lock").filter(|l| !l.is_null() && change == ChangeStatus::None).map(|lock| {
            DriveLock {
                started_at: str_of(lock, "startedAt").map(str::to_owned),
                own_machine: bool_of(lock, "ownMachine"),
            }
        }),
        change,
    }
}

/// `request` as the recorded calls write it.
fn calls_of(request: &SyncRequest) -> Vec<Value> {
    match request {
        SyncRequest::SignIn => vec![json!(["signIn"])],
        SyncRequest::SignOut => vec![json!(["signOut"])],
        SyncRequest::HubOff => vec![json!(["hubEnabled", false])],
        SyncRequest::CheckStrength { .. } => Vec::new(),
        SyncRequest::SavePassword { mode, password } => {
            let name = match mode {
                PasswordMode::Idle => "setPassword",
                PasswordMode::Change => "changePassword",
                PasswordMode::Reenter => "replacePassword",
            };
            vec![json!([name, password.expose()])]
        }
        SyncRequest::RefreshPasswordStatus => vec![json!(["refreshPasswordStatus"])],
        SyncRequest::RetryRemoteCheck => vec![json!(["retryRemoteCheck"])],
        SyncRequest::SetAutoSync(on) => vec![json!(["setConfig", { "autoSync": on }])],
        SyncRequest::SyncNow => {
            let keyboard = json!({ "keyboard": "uid1" });
            ["download", "upload"]
                .into_iter()
                .flat_map(|direction| {
                    [
                        json!(["syncNow", direction, "favorites"]),
                        json!(["syncNow", direction, keyboard.clone()]),
                    ]
                })
                .collect()
        }
        SyncRequest::Resume => vec![json!(["resume"])],
        SyncRequest::Revert => vec![json!(["revert"])],
        SyncRequest::Abandon => vec![json!(["abandon"])],
        SyncRequest::ReleaseLocks => vec![json!(["releaseLocks"])],
        SyncRequest::DeleteUndecryptable(id) => vec![json!(["deleteUndecryptable", [id]])],
    }
}

/// The owner of a data case: it answers as the recording's stand-ins did.
fn answer_of(request: &SyncRequest, case: &Value) -> Option<SyncAnswer> {
    let failed = case.get("answer").filter(|a| !a.is_null());
    let text = |key: &str| failed.and_then(|a| str_of(a, key)).map(str::to_owned);
    let account = |failed: Option<&Value>| match failed {
        None => Ok(()),
        Some(a) if str_of(a, "reason") == Some("syncBusy") => Err(AccountFailure::Busy),
        Some(a) => Err(AccountFailure::Other(str_of(a, "error").map(str::to_owned))),
    };
    match request {
        SyncRequest::SignIn => Some(SyncAnswer::SignedIn(account(failed))),
        SyncRequest::SignOut => Some(SyncAnswer::SignedOut(account(failed))),
        SyncRequest::CheckStrength { id, password } => {
            let strength = if password.expose().starts_with("strong") {
                Strength { score: 4, feedback: Vec::new() }
            } else {
                Strength { score: 1, feedback: vec!["Too short".to_owned(), "Add words".to_owned()] }
            };
            Some(SyncAnswer::Strength { id: *id, strength })
        }
        SyncRequest::SavePassword { .. } => Some(SyncAnswer::PasswordSaved(match failed {
            None => Ok(()),
            Some(_) => Err(PasswordFailure { error: text("error"), reason: text("reason") }),
        })),
        SyncRequest::SyncNow => Some(SyncAnswer::Synced),
        SyncRequest::Resume
        | SyncRequest::Revert
        | SyncRequest::Abandon
        | SyncRequest::ReleaseLocks
        | SyncRequest::DeleteUndecryptable(_) => Some(SyncAnswer::ChangeDone(None)),
        _ => None,
    }
}

/// Answers every request sent, and those the answers send, and returns the
/// calls they stand for.
fn serve(ui: &Ui, cx: &mut TestAppContext, case: &Value, data: &mut SyncData) -> Vec<Value> {
    let mut calls = Vec::new();
    loop {
        let events = ui.take(cx);
        if events.is_empty() {
            return calls;
        }
        for event in events {
            let SettingsEvent::Sync(request) = event else { continue };
            calls.extend(calls_of(&request));
            if let SyncRequest::SetAutoSync(on) = request {
                data.auto_sync = on;
                let mut next = props();
                next.sync = data.clone();
                set_props(ui, cx, next);
            }
            if let Some(reply) = answer_of(&request, case) {
                answer(ui, cx, reply);
            }
        }
    }
}

/// The texts of the lines that hold a time, which the recording wrote in its
/// own time zone, and of the list of failed units.
const NOT_COMPARED: [&str; 3] =
    ["sync-status-time", "sync-password-change-lock-started", "sync-status-partial-details"];

fn compared(test_id: &str) -> bool {
    test_id.starts_with("sync-") && test_id != "sync-auto-row" && test_id != "sync-manual-row"
}

/// Compares the window with what the recording shows after one step;
/// `all` are the test ids the case's recordings and the others ever showed.
fn same_as_recorded(ui: &Ui, cx: &mut TestAppContext, shown: &Value, all: &[String], at: &str) {
    for id in all {
        let found = find(ui, cx, id);
        let Some(recorded) = shown.get(id) else {
            assert!(found.is_none(), "{at}: {id} is shown and was not recorded");
            continue;
        };
        let found = found.unwrap_or_else(|| panic!("{at}: {id} is missing"));
        if found.disabled().is_some() {
            assert_eq!(found.disabled() == Some(true), bool_of(recorded, "disabled"), "{at}: {id} disabled");
        }
        if let (Some(text), Some(label)) = (str_of(recorded, "text"), found.label())
            && !NOT_COMPARED.contains(&id.as_str())
            && !text.is_empty()
        {
            assert_eq!(label, text, "{at}: {id} text");
        }
    }
}

#[gpui_kit::test]
fn the_data_tab_does_what_the_react_one_did(cx: &mut TestAppContext) {
    let goldens = goldens();
    let cases = goldens["data"].as_array().unwrap();
    let mut all: Vec<String> = cases
        .iter()
        .flat_map(|case| case["steps"].as_array().unwrap())
        .flat_map(|step| step["shown"].as_object().unwrap().keys())
        .filter(|id| compared(id))
        .cloned()
        .collect();
    all.sort();
    all.dedup();
    for case in cases {
        let name = str_of(case, "name").unwrap();
        let mut data = sync_data(case);
        let mut first = props();
        first.sync = data.clone();
        let ui = open(cx, first);
        ui.change(cx, |view, _, cx| view.show_tab(SettingsTab::Data, cx));
        ui.take(cx);
        for step in case["steps"].as_array().unwrap() {
            let at = format!("{name}: {}", step["step"]);
            if let Some(action) = step["step"].as_array() {
                let target = action[1].as_str().unwrap();
                if action[0] == "click" {
                    click(&ui, cx, target);
                } else {
                    enter(&ui, cx, "sync-password-input", target);
                }
            }
            let calls = serve(&ui, cx, case, &mut data);
            assert_eq!(Value::Array(calls), step["calls"], "{at}: calls");
            same_as_recorded(&ui, cx, &step["shown"], &all, &at);
        }
    }
}

fn config_of(values: &Value) -> Object {
    let mut config = Object::default();
    for (key, value) in values.as_object().unwrap() {
        config.insert(key.as_str(), pipette_js_json::parse(&value.to_string()).unwrap());
    }
    config
}

fn write_json(write: &Write) -> Value {
    let value: Value = serde_json::from_str(&pipette_js_json::stringify(&write.1)).unwrap();
    json!(["set", write.0, value])
}

fn mcp_of(status: &Value) -> McpStatus {
    McpStatus {
        listening: bool_of(status, "listening"),
        error: str_of(status, "error").map(str::to_owned),
        clients: status["clients"].as_u64().unwrap_or(0) as u32,
        endpoint: str_of(status, "endpoint").unwrap_or("").to_owned(),
        user_data: str_of(status, "userData").unwrap_or("").to_owned(),
        sidecar_path: str_of(status, "sidecarPath").map(str::to_owned),
        can_install_sidecar: bool_of(status, "canInstallSidecar"),
        sidecar_outdated: bool_of(status, "sidecarOutdated"),
    }
}

fn tools_props(case: &Value, config: &Object) -> SettingsProps {
    let mut next = props();
    next.config = ToolsConfig::read(config);
    if let Some(layout) = str_of(case, "defaultLayout").filter(|layout| *layout != "qwerty") {
        next.config.default_layout = layout.to_owned();
    }
    next.mcp = next.config.mcp_enabled.then(|| mcp_of(&case["mcp"]));
    next
}

/// Applies what the window writes, as the app's config does, and returns the
/// calls it stands for.
fn serve_tools(ui: &Ui, cx: &mut TestAppContext, case: &Value, config: &mut Object) -> Vec<Value> {
    let mut calls = Vec::new();
    loop {
        let events = ui.take(cx);
        if events.is_empty() {
            return calls;
        }
        for event in events {
            match event {
                SettingsEvent::Set(writes) => {
                    for write in writes {
                        calls.push(write_json(&write));
                        config.insert(write.0, write.1);
                    }
                    set_props(ui, cx, tools_props(case, config));
                }
                SettingsEvent::InstallMcpCommand => {
                    calls.push(json!(["installSidecar"]));
                    let install = &case["install"];
                    let result = match str_of(install, "path") {
                        Some(path) => Ok(path.to_owned()),
                        None => Err(str_of(install, "error").unwrap_or("").to_owned()),
                    };
                    ui.change(cx, |view, _, cx| view.mcp_installed(result, cx));
                }
                _ => {}
            }
        }
    }
}

#[gpui_kit::test]
fn the_tools_tab_does_what_the_react_one_did(cx: &mut TestAppContext) {
    let goldens = goldens();
    let cases = goldens["tools"].as_array().unwrap();
    let toggles =
        |id: &str| id.ends_with("-toggle") || id.starts_with("settings-mcp-") || id.ends_with("-log-path");
    let mut all: Vec<String> = cases
        .iter()
        .flat_map(|case| case["steps"].as_array().unwrap())
        .flat_map(|step| step["shown"].as_object().unwrap().keys())
        .filter(|id| toggles(id))
        .cloned()
        .collect();
    all.sort();
    all.dedup();
    for case in cases {
        let name = str_of(case, "name").unwrap();
        let mut config = config_of(&case["config"]);
        let ui = open(cx, tools_props(case, &config));
        for step in case["steps"].as_array().unwrap() {
            let at = format!("{name}: {}", step["step"]);
            if let Some(action) = step["step"].as_array() {
                let target = action[1].as_str().unwrap();
                if action[0] == "click" {
                    click(&ui, cx, target);
                } else {
                    enter(&ui, cx, "settings-zoom-factor-input", target);
                    ui.press(cx, "enter");
                }
            }
            let calls = serve_tools(&ui, cx, case, &mut config);
            // The recorded window of the split-key case is not given the new
            // value, so its switch stays; this one is.
            assert_eq!(Value::Array(calls), step["calls"], "{at}: calls");
            let recorded = &step["shown"];
            let without_split = |id: &&String| id.as_str() != "settings-default-split-key-mode-toggle";
            for id in all.iter().filter(without_split) {
                let found = find(&ui, cx, id);
                let Some(recorded) = recorded.get(id) else {
                    assert!(found.is_none(), "{at}: {id} is shown and was not recorded");
                    continue;
                };
                let found = found.unwrap_or_else(|| panic!("{at}: {id} is missing"));
                if let Some(checked) = recorded["checked"].as_bool() {
                    assert_eq!(found.checked(), Some(checked), "{at}: {id} checked");
                }
                if found.disabled().is_some() {
                    assert_eq!(
                        found.disabled() == Some(true),
                        bool_of(recorded, "disabled"),
                        "{at}: {id} disabled"
                    );
                }
                if let (Some(text), Some(label)) = (str_of(recorded, "text"), found.label())
                    && !text.is_empty()
                {
                    assert_eq!(label, text, "{at}: {id} text");
                }
            }
            if let Some(zoom) = recorded["settings-zoom-factor-input"]["value"].as_str() {
                let found = find(&ui, cx, "settings-zoom-factor-input").unwrap();
                assert_eq!(found.value(), Some(zoom), "{at}: the zoom field");
            }
        }
    }
}

#[test]
fn a_password_is_never_printed() {
    let secret = Secret::new("correct horse");
    let request = SyncRequest::SavePassword { mode: PasswordMode::Idle, password: secret.clone() };
    let printed = format!("{secret:?} {request:?} {:?}", SettingsEvent::Sync(request.clone()));
    assert!(!printed.contains("correct"), "{printed}");

    let mut form = SyncForm::default();
    form.type_password("correct horse");
    assert!(!format!("{form:?}").contains("correct"));
}

fn set_password_form() -> (SyncForm, SyncData, u64) {
    let data = SyncData { authenticated: true, ..SyncData::default() };
    let mut form = SyncForm::default();
    let Some(SyncRequest::CheckStrength { id, .. }) = form.type_password("strong-pass") else {
        panic!("typing asks for the strength");
    };
    (form, data, id)
}

#[test]
fn a_rating_of_an_older_text_is_dropped() {
    let (mut form, data, id) = set_password_form();
    form.type_password("strong-passw");
    form.answer(SyncAnswer::Strength { id, strength: Strength { score: 4, feedback: Vec::new() } }, &data);
    assert_eq!(form.strength, None);
    // Without a rating the password is not sent.
    assert_eq!(form.save_password(), None);
    assert!(!form.busy);
}

#[test]
fn a_password_is_sent_once() {
    let (mut form, data, id) = set_password_form();
    form.answer(SyncAnswer::Strength { id, strength: Strength { score: 4, feedback: Vec::new() } }, &data);
    assert!(form.save_password().is_some());
    assert_eq!(form.save_password(), None);
    assert!(form.sync_disabled(&data));
}

#[test]
fn a_reentered_password_is_saved_and_then_synced() {
    let data = SyncData { authenticated: true, password: StoredPassword::Readable, ..SyncData::default() };
    let mut form = SyncForm::default();
    form.start_reenter();
    form.type_password("weak");
    assert!(form.save_password().is_some(), "a password set elsewhere needs no strength");
    assert_eq!(form.answer(SyncAnswer::PasswordSaved(Ok(())), &data), vec![SyncRequest::SyncNow]);
    assert_eq!((form.mode, form.password(), form.busy), (PasswordMode::Idle, "", true));
}

#[test]
fn a_mismatch_reported_before_the_password_was_saved_is_answered() {
    let mut data = SyncData {
        authenticated: true,
        password: StoredPassword::Readable,
        last_result: Some(LastResult {
            seq: 1,
            message: Some("sync.passwordMismatch".to_owned()),
            ..LastResult::default()
        }),
        ..SyncData::default()
    };
    let mut form = SyncForm::default();
    assert!(form.password_mismatch(&data));
    form.start_reenter();
    form.type_password("the other one");
    form.save_password();
    form.answer(SyncAnswer::PasswordSaved(Ok(())), &data);
    assert!(!form.password_mismatch(&data));
    data.last_result.as_mut().unwrap().seq = 2;
    assert!(form.password_mismatch(&data), "a later report shows again");
}

#[test]
fn a_change_that_stopped_takes_the_forms_place() {
    let (mut form, data, _) = set_password_form();
    form.start_change();
    form.password_error = Some("sync.passwordSetFailed".into());
    let after = SyncData {
        change: ChangeStatus::InProgress {
            to_new: true,
            step: ChangeStep::Reencrypting,
            lock_lost: false,
            undecryptable: Vec::new(),
        },
        ..data.clone()
    };
    form.follow(&data, &after);
    assert_eq!((form.mode, form.password()), (PasswordMode::Idle, ""));
    assert_eq!(form.change_error, Some("sync.passwordSetFailed".into()));
}

#[test]
fn a_change_that_fails_part_way_shows_its_error_with_the_change() {
    let data = SyncData { authenticated: true, password: StoredPassword::Readable, ..SyncData::default() };
    let mut form = SyncForm::default();
    form.start_change();
    let Some(SyncRequest::CheckStrength { id, .. }) = form.type_password("strong-pass") else {
        panic!("typing asks for the strength");
    };
    form.answer(SyncAnswer::Strength { id, strength: Strength { score: 4, feedback: Vec::new() } }, &data);
    assert!(form.save_password().is_some());
    // The owner gives the state the change left, then its answer.
    let left = SyncData {
        change: ChangeStatus::InProgress {
            to_new: true,
            step: ChangeStep::Reencrypting,
            lock_lost: false,
            undecryptable: Vec::new(),
        },
        ..data.clone()
    };
    form.follow(&data, &left);
    assert!(form.saving_change(), "the form waits for the answer");
    let failure = PasswordFailure { error: Some("sync.passwordChange.failed".to_owned()), reason: None };
    form.answer(SyncAnswer::PasswordSaved(Err(failure)), &left);
    assert_eq!((form.mode, form.password(), form.busy), (PasswordMode::Idle, "", false));
    assert_eq!(form.change_error, Some("sync.passwordChange.failed".into()));
}

#[test]
fn a_typed_password_goes_when_the_stored_one_can_be_read_again() {
    let unreadable =
        SyncData { authenticated: true, password: StoredPassword::DecryptFailed, ..SyncData::default() };
    let readable = SyncData { password: StoredPassword::Readable, ..unreadable.clone() };
    let mut form = SyncForm::default();
    let Some(SyncRequest::CheckStrength { id, .. }) = form.type_password("an old entry") else {
        panic!("typing asks for the strength");
    };
    form.answer(
        SyncAnswer::Strength { id, strength: Strength { score: 4, feedback: Vec::new() } },
        &unreadable,
    );
    form.follow(&unreadable, &readable);
    assert_eq!((form.password(), form.strength.as_ref()), ("", None));
}

#[test]
fn a_change_of_password_starts_empty() {
    let (mut form, _, id) = set_password_form();
    let data = SyncData { authenticated: true, ..SyncData::default() };
    form.answer(SyncAnswer::Strength { id, strength: Strength { score: 4, feedback: Vec::new() } }, &data);
    form.start_change();
    assert_eq!((form.mode, form.password(), form.strength.as_ref()), (PasswordMode::Change, "", None));
    assert_eq!(form.save_password(), None, "nothing typed is nothing sent");
}

/// A first save during which, or after which, the stored password turns out
/// readable, and which fails: the failure stays in sight.
#[gpui_kit::test]
fn a_failed_first_save_is_shown_once_a_password_is_stored(cx: &mut TestAppContext) {
    for state_before_answer in [true, false] {
        let mut first = props();
        first.sync.authenticated = true;
        let ui = open(cx, first.clone());
        ui.change(cx, |view, _, cx| view.show_tab(SettingsTab::Data, cx));
        enter(&ui, cx, "sync-password-input", "strong-pass");
        let id = strength_id(&ui, cx);
        answer(&ui, cx, SyncAnswer::Strength { id, strength: Strength { score: 4, feedback: Vec::new() } });
        click(&ui, cx, "sync-password-save");
        let mut readable = first.clone();
        readable.sync.password = StoredPassword::Readable;
        let failure = SyncAnswer::PasswordSaved(Err(PasswordFailure {
            error: Some("sync.passwordSetFailed".to_owned()),
            reason: None,
        }));
        if state_before_answer {
            set_props(&ui, cx, readable.clone());
            answer(&ui, cx, failure);
        } else {
            answer(&ui, cx, failure);
            set_props(&ui, cx, readable.clone());
        }
        assert!(find(&ui, cx, "sync-password-set").is_some(), "{state_before_answer}");
        assert!(find(&ui, cx, "sync-password-error").is_some(), "{state_before_answer}");
        // The change form begins empty, without the old failure.
        click(&ui, cx, "sync-password-change-btn");
        assert!(find(&ui, cx, "sync-password-error").is_none(), "{state_before_answer}");
        assert_eq!(find(&ui, cx, "sync-password-input").unwrap().value().unwrap_or(""), "");
        assert_eq!(find(&ui, cx, "sync-password-save").unwrap().disabled(), Some(true));
    }
}

fn strength_id(ui: &Ui, cx: &mut TestAppContext) -> u64 {
    ui.take(cx)
        .into_iter()
        .rev()
        .find_map(|event| match event {
            SettingsEvent::Sync(SyncRequest::CheckStrength { id, .. }) => Some(id),
            _ => None,
        })
        .expect("the strength is asked")
}

#[gpui_kit::test]
fn a_saved_password_empties_the_field(cx: &mut TestAppContext) {
    let mut first = props();
    first.sync.authenticated = true;
    let ui = open(cx, first);
    ui.change(cx, |view, _, cx| view.show_tab(SettingsTab::Data, cx));
    enter(&ui, cx, "sync-password-input", "strong-pass");
    let id = strength_id(&ui, cx);
    // The field shows no password to a reader of the window.
    assert_ne!(find(&ui, cx, "sync-password-input").unwrap().value(), Some("strong-pass"));
    answer(&ui, cx, SyncAnswer::Strength { id, strength: Strength { score: 4, feedback: Vec::new() } });
    click(&ui, cx, "sync-password-save");
    // While it is saved the window has no close button and Escape leaves it.
    assert!(find(&ui, cx, "settings-close").is_none());
    ui.press(cx, "escape");
    assert!(!ui.take(cx).contains(&SettingsEvent::Close));
    answer(&ui, cx, SyncAnswer::PasswordSaved(Ok(())));
    assert!(find(&ui, cx, "settings-close").is_some());
    ui.press(cx, "secondary-z");
    assert_eq!(find(&ui, cx, "sync-password-input").unwrap().value().unwrap_or(""), "");
}

/// The Hub stays enabled through a sign-out from Google.
#[gpui_kit::test]
fn the_hub_is_connected_only_while_signed_in_to_google(cx: &mut TestAppContext) {
    for signed_in in [true, false] {
        let mut props = props();
        props.sync.hub_enabled = true;
        props.sync.authenticated = signed_in;
        let ui = open(cx, props);
        click(&ui, cx, "settings-tab-data");
        assert!(find(&ui, cx, "hub-enable-toggle").is_some(), "it can be disabled either way");
        assert_eq!(find(&ui, cx, "hub-enabled-status").is_some(), signed_in);
        assert_eq!(find(&ui, cx, "hub-requires-auth").is_some(), !signed_in);
    }
}

#[gpui_kit::test]
fn settings_the_app_lacks_are_disabled(cx: &mut TestAppContext) {
    let mut first = props();
    first.features = Features::default();
    first.config.mcp_enabled = true;
    let ui = open(cx, first);
    for id in ["settings-language-packs-button", "settings-key-labels-button", "settings-theme-packs-button"]
    {
        assert_eq!(find(&ui, cx, id).unwrap().disabled(), Some(true), "{id}");
    }
    let mcp = find(&ui, cx, "settings-mcp-toggle").unwrap();
    assert_eq!((mcp.disabled(), mcp.checked()), (Some(true), Some(false)));
    assert!(find(&ui, cx, "settings-mcp-auto-approve-toggle").is_none());
}

#[test]
fn turning_the_tray_off_turns_starting_in_it_off() {
    let mut config = ToolsConfig::read(&Object::default());
    assert_eq!(DEFAULTS.values.get("trayResident"), Some(&false.into()));
    config.tray_resident = true;
    config.start_in_tray = true;
    let writes = pipette_ui::settings::model::toggle_tray_resident(&config);
    assert_eq!(writes, vec![("trayResident", false.into()), ("startInTray", false.into())]);
}

/// The box of the legal text has a scrollbar, whose thumb is dragged.
#[gpui_kit::test]
fn the_legal_text_of_about_is_scrolled_by_its_scrollbar(cx: &mut TestAppContext) {
    use gpui_kit::{InputEvent as _, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent};

    let ui = open(cx, props());
    ui.change(cx, |view, _, cx| view.show_tab(SettingsTab::About, cx));
    let content = find(&ui, cx, "about-legal-content").expect("the box").bounds();
    let first = |cx: &mut TestAppContext| {
        ui.with(cx, |window, _| window.find(("about-legal-section", 0usize)).bounds().origin.y)
    };
    let before = first(cx);

    let from = point(content.right() - px(5.), content.top() + px(10.));
    let to = point(from.x, from.y + px(80.));
    let modifiers = Modifiers::default();
    ui.with(cx, |window, cx| {
        let moved = |position, pressed_button| MouseMoveEvent { position, pressed_button, modifiers };
        window.dispatch_event(moved(from, None).to_platform_input(), cx);
    });
    ui.frame(cx);
    ui.with(cx, |window, cx| {
        let down = MouseDownEvent {
            position: from,
            button: MouseButton::Left,
            modifiers,
            click_count: 1,
            first_mouse: false,
        };
        window.dispatch_event(down.to_platform_input(), cx);
    });
    ui.frame(cx);
    ui.with(cx, |window, cx| {
        let moved = MouseMoveEvent { position: to, pressed_button: Some(MouseButton::Left), modifiers };
        window.dispatch_event(moved.to_platform_input(), cx);
        let up = MouseUpEvent { position: to, button: MouseButton::Left, modifiers, click_count: 1 };
        window.dispatch_event(up.to_platform_input(), cx);
    });
    ui.frame(cx);
    assert!(first(cx) < before, "the text stayed at {before:?}");
}

/// The password's field has the form's height (`px-3 py-2 text-sm`).
#[gpui_kit::test]
fn the_password_field_has_the_forms_height(cx: &mut TestAppContext) {
    let mut first = props();
    first.sync.authenticated = true;
    let ui = open(cx, first);
    ui.change(cx, |view, _, cx| view.show_tab(SettingsTab::Data, cx));
    let field = find(&ui, cx, "sync-password-input").expect("the field");
    assert_eq!(field.bounds().size.height, px(38.));
}
