// SPDX-License-Identifier: GPL-2.0-or-later
//! The saved conditions, the export, the finger assignment, the split view
//! and the footer of the Analyze screen.

use std::sync::{Arc, Mutex};

use crate::analyze_support::{Fixture, Stub, json, lock, open, open_page};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{ElementId, TestAppContext, point, px, size};
use pipette_analyze::filters::{AnalysisTab, DeviceScope};
use pipette_analyze::tapping_term::ConnectedTappingTerm;
use pipette_js_json::Value;
use pipette_keyboard_stores::{analyze_filters_sync_unit, settings_sync_unit};
use pipette_ui::analyze::{ConditionChange, ConditionError, PageEvent, Query, SavedCondition};
use pipette_ui::i18n::{Catalog, set_catalog};

/// Types `text` into the box `id`.
fn type_into(fixture: &Fixture, cx: &mut TestAppContext, id: &'static str, text: &'static str) {
    fixture.click(cx, id);
    fixture.with(cx, |window, cx| window.input(text, cx));
    fixture.frame(cx);
}

fn press(fixture: &Fixture, cx: &mut TestAppContext, key: &'static str) {
    fixture.with(cx, |window, cx| window.press(key, cx));
    fixture.frame(cx);
}

fn part(name: &str, id: &str) -> ElementId {
    ElementId::Name(format!("analyze-filter-store-{name}-{id}").into())
}

/// A condition of the WPM tab over all devices.
fn saved(id: &str, label: &str) -> (SavedCondition, String) {
    let json = r#"{"version":1,"analysisTab":"wpm","range":{"fromMs":1000,"toMs":2000},
"filters":{"deviceScopes":["all"],"appScopes":["Code"],"filterDimension":"app"}}"#;
    let entry = SavedCondition {
        id: id.to_owned(),
        label: label.to_owned(),
        summary: "All devices".to_owned(),
        saved_at: "2026-10-18T12:00:00.000Z".to_owned(),
        link: None,
    };
    (entry, json.to_owned())
}

fn with_saved() -> Stub {
    Stub { conditions: Mutex::new(vec![saved("a", "Work")]), ..Stub::default() }
}

#[gpui_kit::test]
fn a_condition_is_saved_under_a_label_and_overwritten_after_asking(cx: &mut TestAppContext) {
    let fixture = open(cx);
    fixture.click(cx, "analyze-filter-store-toggle");
    assert!(fixture.exists(cx, "analyze-filter-store-empty"));
    type_into(&fixture, cx, "analyze-filter-store-save-input", "Mine");
    // The write may be answered while another window has the keys.
    gpui_kit::VisualTestContext::from_window(fixture.window.into(), cx).deactivate_window();
    fixture.click(cx, "analyze-filter-store-save-submit");
    assert!(fixture.exists(cx, "analyze-filter-store-saved-flash"));
    // The box is empty for the next one, and the panel is as wide as the
    // entry's line of filters.
    let (typed, panel) = fixture.with(cx, |window, _| {
        let typed = window.find("analyze-filter-store-save-input").value().map(str::to_owned);
        (typed, window.find("analyze-filter-store-panel").bounds().size.width)
    });
    assert_eq!(typed.unwrap_or_default(), "");
    assert!(panel > gpui_kit::px(320.), "{panel:?}");
    let saved = lock(&fixture.stub.changes).clone();
    let [ConditionChange::Save { json, label, summary, replace: None }] = saved.as_slice() else {
        panic!("{saved:?}")
    };
    assert_eq!(label, "Mine");
    assert!(json.contains(r#""analysisTab": "summary""#), "{json}");
    assert!(summary.contains("All apps, Current keymap, ") || summary.contains("All apps, —, "), "{summary}");
    type_into(&fixture, cx, "analyze-filter-store-save-input", "Mine");
    fixture.click(cx, "analyze-filter-store-save-submit");
    assert_eq!(lock(&fixture.stub.changes).len(), 1);
    fixture.click(cx, "analyze-filter-store-overwrite-confirm");
    let changes = lock(&fixture.stub.changes).clone();
    assert!(
        matches!(&changes[1], ConditionChange::Save { replace: Some(id), .. } if id == "saved-1"),
        "{changes:?}"
    );
}

#[gpui_kit::test]
fn nothing_is_saved_or_loaded_before_the_conditions_are_read(cx: &mut TestAppContext) {
    let stub = Stub { hold: Mutex::new(true), ..with_saved() };
    let fixture = crate::analyze_support::open_with(cx, stub);
    // The keyboard is chosen; its settings and keymap times are still read.
    fixture.stub.release(|query| matches!(query, Query::Keyboards));
    fixture.frame(cx);
    fixture.click(cx, "analyze-filter-store-toggle");
    type_into(&fixture, cx, "analyze-filter-store-save-input", "Mine");
    let disabled = |cx: &mut TestAppContext, id: ElementId| {
        fixture.with(cx, |window, _| window.find(id.clone()).disabled()) == Some(true)
    };
    assert!(disabled(cx, "analyze-filter-store-save-submit".into()));
    assert!(disabled(cx, part("load", "a")));
    press(&fixture, cx, "enter");
    fixture.click(cx, "analyze-filter-store-save-submit");
    assert!(lock(&fixture.stub.changes).is_empty());

    *lock(&fixture.stub.hold) = false;
    fixture.stub.release(|_| true);
    fixture.frame(cx);
    assert!(!disabled(cx, part("load", "a")));
    fixture.click(cx, "analyze-filter-store-save-submit");
    assert_eq!(lock(&fixture.stub.changes).len(), 1);
}

#[gpui_kit::test]
fn an_entry_is_renamed_and_deleted_after_asking(cx: &mut TestAppContext) {
    let fixture = open_with_saved(cx);
    fixture.click(cx, part("entry-label", "a"));
    press(&fixture, cx, "secondary-a");
    fixture.with(cx, |window, cx| window.input("Home", cx));
    press(&fixture, cx, "enter");
    let renamed = ConditionChange::Rename { id: "a".into(), label: "Home".into() };
    assert_eq!(*lock(&fixture.stub.changes), [renamed]);
    fixture.click(cx, part("delete", "a"));
    fixture.click(cx, part("delete-confirm", "a"));
    assert!(fixture.exists(cx, "analyze-filter-store-empty"));
}

fn open_with_saved(cx: &mut TestAppContext) -> Fixture {
    let fixture = crate::analyze_support::open_with(cx, with_saved());
    fixture.click(cx, "analyze-filter-store-toggle");
    fixture
}

#[gpui_kit::test]
fn loading_a_condition_shows_its_filters_on_the_summary(cx: &mut TestAppContext) {
    let fixture = open_with_saved(cx);
    let screen = fixture.screen.clone();
    fixture.with(cx, |window, cx| {
        screen.update(cx, |screen, cx| screen.show_tab(AnalysisTab::Layer, window, cx));
    });
    fixture.frame(cx);
    fixture.click(cx, part("load", "a"));
    fixture.with(cx, |_, cx| {
        let state = screen.read(cx).state();
        assert_eq!(state.tab, AnalysisTab::Summary);
        let filters = state.filters.as_ref().expect("filters");
        assert_eq!(filters.device_scopes, [DeviceScope::All]);
        assert_eq!(filters.app_scopes, ["Code"]);
    });
    let written = pipette_js_json::stringify(&fixture.stub.last_written());
    assert!(written.contains(r#""appScopes":["Code"]"#), "{written}");
}

#[gpui_kit::test]
fn the_panel_closes_on_a_press_outside_and_on_escape(cx: &mut TestAppContext) {
    let fixture = open_with_saved(cx);
    assert!(fixture.exists(cx, "analyze-filter-store-panel"));
    fixture.click(cx, "analyze-tab-wpm");
    assert!(!fixture.exists(cx, "analyze-filter-store-panel"));
    fixture.click(cx, "analyze-filter-store-toggle");
    fixture.click(cx, "analyze-filter-store-toggle");
    assert!(!fixture.exists(cx, "analyze-filter-store-panel"));
    fixture.click(cx, "analyze-filter-store-toggle");
    press(&fixture, cx, "escape");
    assert!(!fixture.exists(cx, "analyze-filter-store-panel"));
}

#[gpui_kit::test]
fn an_export_writes_a_file_for_each_picked_category(cx: &mut TestAppContext) {
    let fixture = open_with_saved(cx);
    fixture.click(cx, "analyze-filter-store-export-current-csv");
    let header = fixture.label(cx, "analyze-export-common");
    assert!(header.contains("All apps"), "{header}");
    // The filters' button (`px-2 py-1 text-xs`), not the faint one of a format.
    let button = fixture.with(cx, |window, _| window.find("analyze-export-confirm").bounds().size.height);
    assert_eq!(button, gpui_kit::px(26.));
    fixture.click(cx, "analyze-export-toggle-byApp");
    fixture.click(cx, "analyze-export-confirm");
    assert!(cx.did_prompt_for_paths());
    let directory = tempfile::tempdir().expect("a directory");
    let chosen = directory.path().to_path_buf();
    cx.simulate_path_prompt_response(move |_| Some(vec![chosen]));
    fixture.frame(cx);
    assert!(!fixture.exists(cx, "analyze-export-modal"));
    let mut names: Vec<String> = std::fs::read_dir(directory.path())
        .expect("listed")
        .map(|entry| entry.expect("an entry").file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let kinds: Vec<&str> = names.iter().filter_map(|name| name.split('_').next_back()).collect();
    assert_eq!(
        kinds,
        [
            "analyze-activity-keystrokes.csv",
            "analyze-bigrams.csv",
            "analyze-ergonomics.csv",
            "analyze-heatmap-ranking.csv",
            "analyze-interval.csv",
            "analyze-layer.csv",
            "analyze-summary.csv",
            "analyze-wpm.csv",
        ]
    );
    assert!(names[0].starts_with("Board_One_aaaaaaaaaaaa_"), "{names:?}");
}

#[gpui_kit::test]
fn a_cancelled_export_closes_the_dialog(cx: &mut TestAppContext) {
    let fixture = open_with_saved(cx);
    fixture.click(cx, part("csv", "a"));
    fixture.click(cx, "analyze-export-confirm");
    cx.simulate_path_prompt_response(|_| None);
    fixture.frame(cx);
    assert!(!fixture.exists(cx, "analyze-export-modal"));
}

#[gpui_kit::test]
fn a_finger_is_assigned_to_a_key_and_saved(cx: &mut TestAppContext) {
    let fixture = open(cx);
    fixture.click(cx, "analyze-tab-ergonomics");
    fixture.click(cx, "analyze-finger-assignment-open");
    fixture.with(cx, |window, cx| {
        window.click_at("analyze-finger-board", point(px(20.), px(20.)), cx);
    });
    fixture.frame(cx);
    fixture.click(cx, "finger-select-right-index");
    fixture.click(cx, "finger-assignment-save");
    assert!(!fixture.exists(cx, "finger-assignment-modal"));
    let written = pipette_js_json::stringify(&fixture.stub.last_written());
    assert!(written.contains(r#""fingerAssignments":{"0,0":"right-index"}"#), "{written}");
}

/// The dialog opened while the settings could not be read holds none of the
/// stored assignments: Save must not replace them with what it holds.
#[gpui_kit::test]
fn a_save_puts_its_changes_over_the_stored_assignments(cx: &mut TestAppContext) {
    let fixture = open(cx);
    fixture.click(cx, "analyze-tab-ergonomics");
    fixture.click(cx, "analyze-finger-assignment-open");
    *lock(&fixture.stub.analyze) = Some(json(r#"{"fingerAssignments":{"1,1":"left-ring"}}"#));
    fixture.with(cx, |window, cx| {
        window.click_at("analyze-finger-board", point(px(20.), px(20.)), cx);
    });
    fixture.frame(cx);
    fixture.click(cx, "finger-select-right-index");
    fixture.click(cx, "finger-assignment-save");
    let written = pipette_js_json::stringify(&fixture.stub.last_written());
    assert!(written.contains(r#""fingerAssignments":{"1,1":"left-ring","0,0":"right-index"}"#), "{written}");
}

/// A reset takes back what the dialog showed.
#[gpui_kit::test]
fn a_reset_removes_the_assignments_the_dialog_showed(cx: &mut TestAppContext) {
    let stored = r#"{"fingerAssignments":{"0,0":"left-ring"}}"#;
    let stub = Stub { analyze: Mutex::new(Some(json(stored))), ..Stub::default() };
    let (fixture, _) = open_page(cx, stub);
    fixture.click(cx, "analyze-tab-ergonomics");
    fixture.click(cx, "analyze-finger-assignment-open");
    fixture.click(cx, "finger-assignment-reset-all");
    fixture.click(cx, "finger-assignment-save");
    let written = pipette_js_json::stringify(&fixture.stub.last_written());
    assert!(written.contains(r#""fingerAssignments":{}"#), "{written}");
}

#[gpui_kit::test]
fn the_second_pane_keeps_filters_of_its_own(cx: &mut TestAppContext) {
    let (fixture, page) = open_page(cx, Stub::default());
    fixture.click(cx, "analyze-split-toggle");
    assert!(fixture.exists(cx, "analyze-pane-b"));
    fixture.with(cx, |window, cx| window.within("analyze-pane-b").click("analyze-tab-wpm", cx));
    fixture.frame(cx);
    fixture.with(cx, |window, cx| {
        window.within("analyze-pane-b").click("analyze-filter-wpm-view-mode", cx);
    });
    fixture.frame(cx);
    press(&fixture, cx, "down");
    press(&fixture, cx, "enter");
    let written = fixture.stub.last_written();
    let field = |name| written.as_object().and_then(|o| o.get(name));
    assert!(matches!(field("compareFilters"), Some(Value::Object(_))), "{written:?}");
    assert!(field("filters").is_none(), "{written:?}");
    // A window too narrow for two panes shows one.
    cx.simulate_window_resize(fixture.window.into(), size(px(1200.), px(900.)));
    fixture.frame(cx);
    assert!(!fixture.exists(cx, "analyze-pane-b"));
    cx.simulate_window_resize(fixture.window.into(), size(px(1440.), px(900.)));
    fixture.frame(cx);
    cx.update(|cx| assert!(page.read(cx).second_pane().is_some()));
}

/// Half a window is narrow for the cards: what does not fit goes on a line of
/// its own or is cut short.
#[gpui_kit::test]
fn the_summary_stays_within_its_frames_in_the_split_view(cx: &mut TestAppContext) {
    let (fixture, _) = open_page(cx, Stub::default());
    let body = json(
        r#"{"analyze":{"streakGoal":{"currentValue":"Three of ten days in a row"},
"filters":{"appOption":{"none":"Every application"}}}}"#,
    );
    fixture.with(cx, |_, cx| set_catalog(Catalog::with_pack("test", &body), cx));
    fixture.click(cx, "analyze-split-toggle");
    let streak = "analyze-stat-analyze.streakGoal.currentStreakLabel";
    let value = format!("{streak}-value");
    let parts = [
        (value.as_str(), streak),
        ("analyze-streak-goal-keystrokes-unit", "analyze-stat-analyze.streakGoal.goalLabel"),
        ("analyze-filter-chip", "analyze-filters"),
    ];
    let outside = fixture.with(cx, |window, _| {
        let pane = window.within("analyze-pane-b");
        let right = |name: &str| pane.find(ElementId::Name(name.to_owned().into())).bounds().right();
        let over = parts.iter().map(|(part, frame)| (*part, right(part) - right(frame)));
        over.filter(|(_, by)| *by > px(0.)).map(|(part, by)| format!("{part} by {by}")).collect::<Vec<_>>()
    });
    assert!(outside.is_empty(), "{outside:?}");
}

#[gpui_kit::test]
fn the_footer_warns_of_a_comparison_and_asks_to_go_back(cx: &mut TestAppContext) {
    let (fixture, page) = open_page(cx, Stub::default());
    let backs = Arc::new(Mutex::new(0));
    let counted = Arc::clone(&backs);
    cx.update(|cx| {
        cx.subscribe(&page, move |_, _: &PageEvent, _| *lock(&counted) += 1).detach();
    });
    assert_eq!(fixture.label(cx, "analyze-skip-warning"), "");
    fixture.click(cx, "analyze-tab-layoutComparison");
    fixture.choose(cx, "analyze-layout-comparison-target-select", &["down", "enter"]);
    let warning = fixture.label(cx, "analyze-skip-warning");
    assert!(warning.starts_with("10.0% of events"), "{warning}");
    fixture.click(cx, "analyze-tab-summary");
    assert_eq!(fixture.label(cx, "analyze-skip-warning"), "");
    fixture.click(cx, "analyze-back");
    assert_eq!(*lock(&backs), 1);
}

#[gpui_kit::test]
fn what_a_sync_brings_is_read_again(cx: &mut TestAppContext) {
    let fixture = open_with_saved(cx);
    lock(&fixture.stub.conditions).push(saved("b", "From elsewhere"));
    let settings = |q: &Query| matches!(q, Query::Settings { .. });
    let asked = fixture.stub.asked(settings);
    let screen = fixture.screen.clone();
    fixture.with(cx, |window, cx| {
        screen.update(cx, |screen, cx| {
            screen.sync_applied(&analyze_filters_sync_unit("kb1"), window, cx);
            screen.sync_applied(&settings_sync_unit("kb1"), window, cx);
            screen.sync_applied(&settings_sync_unit("kb2"), window, cx);
        });
    });
    fixture.frame(cx);
    assert!(fixture.exists(cx, part("entry", "b")));
    assert_eq!(fixture.stub.asked(settings), asked + 1);
}

#[gpui_kit::test]
fn the_one_filtered_run_of_the_connected_keyboard_opens_its_timeline(cx: &mut TestAppContext) {
    let filters = r#"{"filters":{"filterDimension":"typingTest","typingTestScopes":["words"],
"runIdScopes":["run-1"]}}"#;
    let stub = Stub { analyze: Mutex::new(Some(json(filters))), ..Stub::default() };
    let (fixture, page) = open_page(cx, stub);
    assert!(!fixture.exists(cx, "analyze-open-run-timeline"));
    let asked = Arc::new(Mutex::new(Vec::new()));
    let heard = Arc::clone(&asked);
    cx.update(|cx| {
        cx.subscribe(&page, move |_, event: &PageEvent, _| {
            if let PageEvent::OpenRunTimeline(run) = event {
                lock(&heard).push(run.clone());
            }
        })
        .detach();
    });
    let page_view = page.clone();
    fixture.with(cx, |window, cx| {
        let term = ConnectedTappingTerm { term_ms: 200., reported: true };
        page_view.update(cx, |page, cx| {
            page.set_connected_term(Some(("kb1".to_owned(), term)), window, cx);
        });
    });
    fixture.frame(cx);
    fixture.click(cx, "analyze-open-run-timeline");
    assert_eq!(*lock(&asked), ["run-1"]);
}

#[gpui_kit::test]
fn a_change_of_language_builds_the_view_again(cx: &mut TestAppContext) {
    let fixture = open(cx);
    let id = "analyze-stat-analyze.summary.today.keystrokesLabel";
    assert_eq!(fixture.label(cx, id), "Keystrokes: 3,384 keys");
    let body = json(r#"{"analyze":{"summary":{"today":{"keystrokesLabel":"Touches"}}}}"#);
    fixture.with(cx, |_, cx| set_catalog(Catalog::with_pack("test", &body), cx));
    fixture.frame(cx);
    assert_eq!(fixture.label(cx, id), "Touches: 3,384 keys");
}

/// A save the store refuses and a rename and a delete it cannot write are
/// told in the panel; what was typed stays.
#[gpui_kit::test]
fn a_refused_change_is_told_in_the_panel(cx: &mut TestAppContext) {
    let fixture = open_with_saved(cx);
    let told = |fixture: &Fixture, cx: &mut TestAppContext| {
        fixture
            .exists(cx, "analyze-filter-store-error")
            .then(|| fixture.label(cx, "analyze-filter-store-error"))
    };
    *lock(&fixture.stub.refusal) = Some(ConditionError::Full);
    type_into(&fixture, cx, "analyze-filter-store-save-input", "Fifty-first");
    fixture.click(cx, "analyze-filter-store-save-submit");
    let full = told(&fixture, cx).expect("the error");
    assert!(full.contains("(50)"), "{full}");
    assert!(!fixture.exists(cx, "analyze-filter-store-saved-flash"));
    let typed = fixture
        .with(cx, |window, _| window.find("analyze-filter-store-save-input").value().map(str::to_owned));
    assert_eq!(typed.as_deref(), Some("Fifty-first"));
    let banner = ElementId::Name("analyze-filter-store-error".into());
    fixture.click(cx, ElementId::NamedChild(Arc::new(banner), "close".into()));
    assert!(told(&fixture, cx).is_none());

    *lock(&fixture.stub.refusal) = Some(ConditionError::Failed);
    fixture.click(cx, part("delete", "a"));
    fixture.click(cx, part("delete-confirm", "a"));
    let failed = told(&fixture, cx).expect("the error");
    assert_eq!(failed, "Failed to save search condition");

    // The next change that goes through takes it away.
    *lock(&fixture.stub.refusal) = None;
    fixture.click(cx, part("delete", "a"));
    fixture.click(cx, part("delete-confirm", "a"));
    assert!(told(&fixture, cx).is_none());
}
