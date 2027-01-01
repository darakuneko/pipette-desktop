// SPDX-License-Identifier: GPL-2.0-or-later
//! The notices, the About tab and the update window beside what those of
//! 0.6.x showed and did for the same answers, recorded once
//! (tests/fixtures/notices.json).

#![allow(clippy::unwrap_used)] // a recording that does not read fails the test

mod common;
mod picker_support;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{App, ElementId, TestAppContext, Window, div};
use picker_support::{Fixture, Shown, open_sized, show};
use pipette_app_config::Object;
use pipette_notification::AppNotification;
use pipette_ui::settings::legal::LEGAL_SECTIONS;
use pipette_ui::settings::model::{Features, ToolsConfig};
use pipette_ui::settings::notices::{
    self, InstallPhase, NoticeDialog, NoticeEvent, UpdateCheck, UpdateDialog, UpdateError, UpdateEvent,
    UpdatePrompt, sync_update_banner,
};
use pipette_ui::settings::sync::SyncData;
use pipette_ui::settings::{Notices, SettingsDialog, SettingsEvent, SettingsProps, SettingsTab};
use serde_json::Value;

fn goldens() -> Value {
    serde_json::from_str(include_str!("fixtures/notices.json")).unwrap()
}

fn text(value: &Value) -> String {
    value.as_str().unwrap().to_owned()
}

fn list(value: &Value) -> &Vec<Value> {
    value.as_array().unwrap()
}

fn notifications(value: &Value) -> Vec<AppNotification> {
    serde_json::from_value(value.clone()).unwrap()
}

/// The day the recording (in UTC) wrote for each notice, by its title.
fn days(goldens: &Value) -> Vec<(String, String)> {
    goldens["startup"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|case| case["shown"]["items"].as_array())
        .flatten()
        .map(|item| (text(&item["title"]), text(&item["date"])))
        .collect()
}

/// The notices with their days, as the owner writes them.
fn with_days(notices_: &[AppNotification]) -> Vec<notices::Notice> {
    let days = days(&goldens());
    let by_title = |title: &str| days.iter().find(|(have, _)| have == title).unwrap().1.clone();
    let mut shown = notices::shown(notices_, str::to_owned);
    for notice in &mut shown {
        notice.date = by_title(&notice.title);
    }
    shown
}

/// Compares the list the window shows with the recorded items.
fn same_items<S: 'static>(ui: &Fixture<S>, cx: &mut TestAppContext, items: &[Value]) {
    for (index, item) in items.iter().enumerate() {
        for name in ["title", "kind", "body", "date"] {
            let id = ElementId::Name(format!("notice-{index}-{name}").into());
            let label = ui.with(cx, |window, _| window.find(id).label().map(str::to_owned));
            assert_eq!(label, Some(text(&item[name])), "notice {index} {name}");
        }
    }
    let next = ElementId::Name(format!("notice-{}-title", items.len()).into());
    assert!(ui.with(cx, |window, _| window.try_find(next).is_none()), "one notice too many");
}

fn props() -> SettingsProps {
    SettingsProps {
        config: ToolsConfig::read(&Object::default()),
        sync: SyncData::default(),
        features: Features { mcp: true, pack_windows: true, update_check: true },
        log_dir: None,
        language_name: "English".to_owned(),
        theme: "system".to_owned(),
        theme_pack_name: None,
        layouts: Vec::new(),
        layouts_known: false,
        mcp: None,
        notices: Notices::Loading,
        app_version: "1.2.3".to_owned(),
    }
}

thread_local! {
    static PROPS: RefCell<Option<SettingsProps>> = const { RefCell::new(None) };
    static PROMPT: RefCell<Option<(UpdatePrompt, bool)>> = const { RefCell::new(None) };
    static NOTICES: RefCell<Vec<notices::Notice>> = const { RefCell::new(Vec::new()) };
}

type Settings = Fixture<Shown<SettingsDialog, SettingsEvent>>;

fn settings(cx: &mut TestAppContext, props: SettingsProps, tab: SettingsTab) -> Settings {
    PROPS.with_borrow_mut(|next| *next = Some(props));
    let ui: Settings = show(cx, (1200., 1400.), |window: &mut Window, cx: &mut App| {
        let props = PROPS.with_borrow_mut(Option::take).expect("the props of the window");
        cx.new(|cx| SettingsDialog::new(props, window, cx))
    });
    ui.change(cx, |view, _, cx| view.show_tab(tab, cx));
    ui.take(cx);
    ui
}

fn label<S: 'static>(ui: &Fixture<S>, cx: &mut TestAppContext, id: &'static str) -> Option<String> {
    ui.with(cx, |window, _| window.try_find(id).and_then(|found| found.label().map(str::to_owned)))
}

fn click<S: 'static>(ui: &Fixture<S>, cx: &mut TestAppContext, id: &'static str) {
    ui.with(cx, |window, cx| window.click(id, cx));
    ui.frame(cx);
    ui.frame(cx);
}

#[test]
fn the_tab_shows_the_newest_three() {
    for case in list(&goldens()["tabs"]) {
        let shown = notices::recent(&notifications(&case["notices"]));
        let titles: Vec<&str> = shown.iter().map(|notice| notice.title.as_str()).collect();
        let recorded: Vec<String> =
            list(&case["shown"]["items"]).iter().map(|item| text(&item["title"])).collect();
        assert_eq!(titles, recorded);
    }
}

#[test]
fn startup_shows_what_was_not_seen_and_remembers_the_newest() {
    for case in list(&goldens()["startup"]) {
        let last_seen = case["lastSeen"].as_str();
        let unseen = notices::unseen(&notifications(&case["notices"]), last_seen);
        let titles: Vec<&str> = unseen.iter().map(|notice| notice.title.as_str()).collect();
        let Some(items) = case["shown"]["items"].as_array() else {
            assert!(titles.is_empty(), "{last_seen:?}: {titles:?}");
            assert_eq!(notices::seen(&unseen), None);
            continue;
        };
        let recorded: Vec<String> = items.iter().map(|item| text(&item["title"])).collect();
        assert_eq!(titles, recorded, "{last_seen:?}");
        let write = notices::seen(&unseen).unwrap();
        let written = serde_json::json!([["set", write.0, write.1.as_str().unwrap()]]);
        assert_eq!(written, case["onClose"], "{last_seen:?}");
    }
}

#[gpui_kit::test]
fn the_tab_shows_each_notice_as_recorded(cx: &mut TestAppContext) {
    for case in list(&goldens()["tabs"]) {
        let mut first = props();
        let shown = with_days(&notices::recent(&notifications(&case["notices"])));
        first.notices = Notices::Loaded(shown);
        let ui = settings(cx, first, SettingsTab::Notification);
        same_items(&ui, cx, list(&case["shown"]["items"]));
        assert_eq!(label(&ui, cx, "notification-empty"), case["shown"]["empty"].as_str().map(str::to_owned));
    }
}

#[gpui_kit::test]
fn the_startup_window_shows_the_recorded_notices_and_closes(cx: &mut TestAppContext) {
    let goldens = goldens();
    let case = &goldens["startup"][0];
    let unseen = notices::unseen(&notifications(&case["notices"]), None);
    NOTICES.with_borrow_mut(|next| *next = with_days(&unseen));
    let ui: Fixture<Shown<NoticeDialog, NoticeEvent>> =
        show(cx, (1200., 1400.), |_: &mut Window, cx: &mut App| {
            let notices = NOTICES.with_borrow_mut(std::mem::take);
            cx.new(|_| NoticeDialog::new(notices))
        });
    assert_eq!(label(&ui, cx, "notification-modal"), Some(text(&case["shown"]["title"])));
    same_items(&ui, cx, list(&case["shown"]["items"]));
    click(&ui, cx, "notification-modal-close");
    ui.press(cx, "escape");
    assert_eq!(ui.take(cx), vec![NoticeEvent::Close, NoticeEvent::Close]);
}

fn check_of(value: &Value) -> UpdateCheck {
    match value["status"].as_str().unwrap() {
        "disabled" => UpdateCheck::Disabled,
        "upToDate" => UpdateCheck::UpToDate,
        "failed" => UpdateCheck::Failed(error_of(value["code"].as_str().unwrap())),
        _ => UpdateCheck::Available {
            version: text(&value["version"]),
            current_version: text(&value["currentVersion"]),
            release_url: text(&value["releaseUrl"]),
            skipped: value["skipped"].as_bool().unwrap(),
        },
    }
}

fn error_of(code: &str) -> UpdateError {
    match code {
        "network" => UpdateError::Network,
        "signature" => UpdateError::Signature,
        "permission" => UpdateError::Permission,
        "cancelled" => UpdateError::Cancelled,
        "busy" => UpdateError::Busy,
        "previousAppNotRestored" => UpdateError::PreviousAppNotRestored,
        _ => UpdateError::Unknown,
    }
}

#[gpui_kit::test]
fn the_about_tab_checks_for_updates_as_recorded(cx: &mut TestAppContext) {
    for case in list(&goldens()["about"]) {
        let ui = settings(cx, props(), SettingsTab::About);
        let before = &case["before"];
        for (id, key) in [
            ("about-app-name", "name"),
            ("about-app-version", "version"),
            ("about-license", "license"),
            ("about-update-check", "check"),
        ] {
            assert_eq!(label(&ui, cx, id), Some(text(&before[key])), "{id}");
        }
        click(&ui, cx, "about-update-check");
        assert_eq!(ui.take(cx), vec![SettingsEvent::CheckForUpdate]);
        let result = check_of(&case["check"]);
        ui.change(cx, |view, _, cx| view.update_checked(result, cx));
        let after = &case["after"];
        assert_eq!(label(&ui, cx, "about-update-result"), after["result"].as_str().map(str::to_owned));
        assert_eq!(label(&ui, cx, "about-update-open"), after["open"].as_str().map(str::to_owned));
        if after["open"].is_null() {
            continue;
        }
        click(&ui, cx, "about-update-open");
        // The app shows the update window, over Settings.
        let prompt = UpdatePrompt::Available {
            version: text(&case["check"]["version"]),
            current_version: text(&case["check"]["currentVersion"]),
            release_url: text(&case["check"]["releaseUrl"]),
        };
        assert_eq!(ui.take(cx), vec![SettingsEvent::ShowUpdate(prompt)]);
    }
}

#[gpui_kit::test]
fn a_late_answer_of_a_check_left_behind_is_not_shown(cx: &mut TestAppContext) {
    let ui = settings(cx, props(), SettingsTab::About);
    click(&ui, cx, "about-update-check");
    ui.change(cx, |view, _, cx| view.show_tab(SettingsTab::Tools, cx));
    ui.change(cx, |view, _, cx| view.show_tab(SettingsTab::About, cx));
    ui.change(cx, |view, _, cx| view.update_checked(UpdateCheck::UpToDate, cx));
    assert_eq!(label(&ui, cx, "about-update-result"), None);
}

#[gpui_kit::test]
fn an_app_that_cannot_check_shows_the_button_disabled(cx: &mut TestAppContext) {
    let mut first = props();
    first.features.update_check = false;
    let ui = settings(cx, first, SettingsTab::About);
    let disabled = ui.with(cx, |window, _| window.find("about-update-check").disabled());
    assert_eq!(disabled, Some(true));
}

fn prompt_of(value: &Value) -> UpdatePrompt {
    if value["kind"] == "available" {
        return UpdatePrompt::Available {
            version: text(&value["version"]),
            current_version: text(&value["currentVersion"]),
            release_url: text(&value["releaseUrl"]),
        };
    }
    UpdatePrompt::Failed {
        version: text(&value["version"]),
        code: error_of(value["code"].as_str().unwrap()),
        release_url: text(&value["releaseUrl"]),
        backup_path: value["backupPath"].as_str().map(str::to_owned),
    }
}

#[gpui_kit::test]
fn the_update_window_shows_and_sends_what_was_recorded(cx: &mut TestAppContext) {
    for case in list(&goldens()["update"]) {
        let can_skip = case["canSkip"].as_bool().unwrap();
        let prompt = prompt_of(&case["prompt"]);
        PROMPT.with_borrow_mut(|next| *next = Some((prompt, can_skip)));
        let ui: Fixture<Shown<UpdateDialog, UpdateEvent>> =
            show(cx, (1200., 1000.), |_: &mut Window, cx: &mut App| {
                let (prompt, can_skip) = PROMPT.with_borrow_mut(Option::take).expect("a prompt");
                cx.new(|_| UpdateDialog::new(prompt, can_skip))
            });
        let shown = &case["shown"];
        assert_eq!(label(&ui, cx, "update-modal"), Some(text(&shown["title"])));
        assert_eq!(label(&ui, cx, "update-modal-message"), shown["message"].as_str().map(str::to_owned));
        assert_eq!(label(&ui, cx, "update-modal-release-link"), Some(text(&shown["link"])));
        let errors: Vec<String> = ["update-modal-error", "update-modal-error-hint"]
            .into_iter()
            .filter_map(|id| label(&ui, cx, id))
            .collect();
        assert_eq!(errors, list(&shown["error"]).iter().map(text).collect::<Vec<_>>());
        // The buttons after the link, in order.
        let recorded: Vec<String> = list(&shown["buttons"]).iter().skip(1).map(text).collect();
        let buttons: Vec<String> = ["update-modal-skip", "update-modal-later", "update-modal-install"]
            .into_iter()
            .filter_map(|id| label(&ui, cx, id))
            .collect();
        assert_eq!(buttons, recorded);
        let install = ui.with(cx, |window, _| window.try_find("update-modal-install").map(|f| f.disabled()));
        assert!(install.is_none_or(|disabled| disabled != Some(true)));

        click(&ui, cx, "update-modal-release-link");
        for id in ["update-modal-skip", "update-modal-later", "update-modal-close"] {
            if label(&ui, cx, id).is_some() {
                click(&ui, cx, id);
            }
        }
        let calls: Vec<Value> = ui
            .take(cx)
            .into_iter()
            .map(|event| match event {
                UpdateEvent::OpenReleasePage(url) => serde_json::json!(["openExternal", url]),
                UpdateEvent::Skip(_) => serde_json::json!(["skip"]),
                UpdateEvent::Close => serde_json::json!(["close"]),
                UpdateEvent::Install(version) => serde_json::json!(["install", version]),
            })
            .collect();
        assert_eq!(&calls, list(&case["calls"]));
    }
}

#[test]
fn the_legal_text_is_the_apps() {
    let recorded: Vec<(String, Vec<String>)> = list(&goldens()["legal"])
        .iter()
        .map(|section| (text(&section["title"]), list(&section["paragraphs"]).iter().map(text).collect()))
        .collect();
    let shown: Vec<(String, Vec<String>)> = LEGAL_SECTIONS
        .iter()
        .map(|(title, paragraphs)| {
            ((*title).to_owned(), paragraphs.iter().map(|p| (*p).to_owned()).collect())
        })
        .collect();
    assert_eq!(shown, recorded);
}

#[gpui_kit::test]
fn the_banner_opens_the_download_page_and_is_dismissed(cx: &mut TestAppContext) {
    common::init(cx);
    let counts: Rc<(Cell<u32>, Cell<u32>)> = Rc::default();
    let ui = open_sized(cx, (800., 600.), counts.clone(), |counts, _, cx| {
        let (opened, dismissed) = (counts.clone(), counts.clone());
        let banner = sync_update_banner(
            cx,
            move |_, _, _| opened.0.set(opened.0.get() + 1),
            move |_, _| dismissed.1.set(dismissed.1.get() + 1),
        );
        div().w_full().child(banner).into_any_element()
    });
    click(&ui, cx, "sync-update-download");
    let close = common::part("sync-update-banner", "close");
    ui.with(cx, |window, cx| window.click(close, cx));
    assert_eq!((counts.0.get(), counts.1.get()), (1, 1));
}

/// What the window shows of an install, in the recording's terms.
fn install_shown(ui: &Fixture<Shown<UpdateDialog, UpdateEvent>>, cx: &mut TestAppContext, shown: &Value) {
    let text_of = |key: &str| shown[key].as_str().map(str::to_owned);
    assert_eq!(label(ui, cx, "update-modal-progress"), text_of("progress"), "{shown}");
    assert_eq!(label(ui, cx, "update-modal-restarting"), text_of("restarting"), "{shown}");
    let errors: Vec<String> = ["update-modal-error", "update-modal-error-hint"]
        .into_iter()
        .filter_map(|id| label(ui, cx, id))
        .collect();
    assert_eq!(errors, list(&shown["error"]).iter().map(text).collect::<Vec<_>>());
    let close = ui.with(cx, |window, _| window.try_find("update-modal-close").is_some());
    assert_eq!(Some(close), shown["close"].as_bool(), "{shown}");
    let recorded: Vec<String> = list(&shown["buttons"]).iter().skip(1).map(text).collect();
    let buttons: Vec<String> = ["update-modal-skip", "update-modal-later", "update-modal-install"]
        .into_iter()
        .filter_map(|id| label(ui, cx, id))
        .collect();
    assert_eq!(buttons, recorded, "{shown}");
    if let Some(bar) = shown["bar"].as_str() {
        let percent: f32 = bar.trim_end_matches('%').parse().unwrap();
        let (filled, whole) = ui.with(cx, |window, _| {
            let width = |id: &'static str| f32::from(window.find(id).bounds().size.width);
            (width("update-modal-bar"), width("update-modal-track"))
        });
        assert!((filled - whole * percent / 100.).abs() < 1., "{filled} of {whole} for {percent}%");
    }
}

#[gpui_kit::test]
fn an_install_is_shown_as_recorded(cx: &mut TestAppContext) {
    let goldens = goldens();
    for case in list(&goldens["installs"]) {
        PROMPT.with_borrow_mut(|next| *next = Some((prompt_of(&goldens["update"][0]["prompt"]), true)));
        let ui: Fixture<Shown<UpdateDialog, UpdateEvent>> =
            show(cx, (1200., 1000.), |_: &mut Window, cx: &mut App| {
                let (prompt, can_skip) = PROMPT.with_borrow_mut(Option::take).expect("a prompt");
                cx.new(|_| UpdateDialog::new(prompt, can_skip))
            });
        click(&ui, cx, "update-modal-install");
        assert_eq!(ui.take(cx), vec![UpdateEvent::Install("2.0.0".to_owned())]);
        let progress = &case["progress"];
        let phase = InstallPhase::Installing {
            downloaded: progress["downloaded"].as_u64().unwrap_or(0),
            total: progress["total"].as_u64(),
        };
        ui.change(cx, |view, _, cx| view.set_phase(phase, cx));
        install_shown(&ui, cx, &case["during"]);
        // While it runs, nothing closes it.
        ui.press(cx, "escape");
        assert!(ui.take(cx).is_empty());

        let result = &case["result"];
        if result.is_null() {
            continue;
        }
        let phase = match result["status"].as_str().unwrap() {
            "restarting" => InstallPhase::Restarting,
            _ => InstallPhase::Failed(error_of(result["code"].as_str().unwrap())),
        };
        ui.change(cx, |view, _, cx| view.set_phase(phase, cx));
        install_shown(&ui, cx, &case["after"]);
    }
}
