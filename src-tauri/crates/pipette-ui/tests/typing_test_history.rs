// SPDX-License-Identifier: GPL-2.0-or-later
//! The history dialog, the timeline and the view only mode of the typing
//! test screen.

mod typing_support;

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::{ElementId, TestAppContext};
use pipette_typing_test::results::TypingTestResult;
use pipette_typing_test::run_state::RunStatus;
use pipette_ui::keyboard::KeyboardProps;
use pipette_ui::typing_test::TypingScreenEvent;
use typing_support::screen::{Fixture, Start, WORDS, open, open_with, setup};
use typing_support::{json, lock};

/// 2026-09-21, past the screen's start of the clock.
const NOW: u64 = 1_790_000_000_000;

fn button(id: &'static str, at: usize) -> ElementId {
    ElementId::from((id, at))
}

fn result(date: &str, wpm: u32, name: &str, run_id: &str) -> TypingTestResult {
    let text = format!(
        r#"{{"date":"{date}","wpm":{wpm},"accuracy":96,"wordCount":15,"correctChars":70,
        "incorrectChars":3,"durationSeconds":12,"mode":"words","mode2":15,"language":"english",
        "name":"{name}","runId":"{run_id}","mistakes":{{"a":2}},"errorSubstitutions":2,
        "errorOmissions":0,"errorInsertions":0,"errorTargetChars":100}}"#
    );
    TypingTestResult::from_value(&json(&text)).expect("a result")
}

const FIRST: &str = "2026-09-15T10:00:00.000Z";
const SECOND: &str = "2026-09-10T10:00:00.000Z";
const OLD: &str = "2026-01-05T10:00:00.000Z";

fn log(run_id: &str) -> pipette_js_json::Value {
    json(&format!(
        r#"{{"runId":"{run_id}","uid":"uid","startedAt":"{FIRST}","durationMs":900,"mode":"words",
        "language":"english","words":[{{"index":0,"display":"ab","typed":"ac","correct":false,
        "keystrokes":[
          {{"pressMs":0,"releaseMs":90,"keycode":4,"row":0,"col":0,"expectedChar":"a","correct":true,
            "overlapped":false}},
          {{"pressMs":200,"releaseMs":300,"keycode":6,"row":0,"col":1,"expectedChar":"b",
            "correct":false,"overlapped":false,"typedChar":"c","mistakeKey":"b"}},
          {{"pressMs":900,"keycode":44,"row":0,"col":2}}
        ]}}]}}"#
    ))
}

fn started() -> Start {
    let mut start = setup(WORDS, "t", r#""abc""#);
    start.setup.prefs.history = vec![
        result(FIRST, 80, "", "run-1"),
        result(SECOND, 60, "warm", "run-2"),
        result(OLD, 40, "", "run-3"),
    ];
    lock(&start.services.logs).insert("run-1".to_owned(), log("run-1"));
    start
}

fn history(cx: &mut TestAppContext, start: Start) -> Fixture {
    let fixture = open_with(cx, start, false);
    fixture.clock.advance(NOW);
    fixture.click(cx, "typing-history-open");
    fixture
}

fn rows(fixture: &Fixture, cx: &mut TestAppContext) -> usize {
    (0..5).filter(|&at| fixture.exists(cx, button("typing-history-delete", at))).count()
}

#[gpui_kit::test]
fn the_history_lists_the_last_month_and_exports_what_it_shows(cx: &mut TestAppContext) {
    let fixture = history(cx, started());
    assert_eq!(rows(&fixture, cx), 2);
    // Only the run with a log has a timeline.
    assert!(fixture.exists(cx, button("typing-history-timeline", 0)));
    assert!(!fixture.exists(cx, button("typing-history-timeline", 1)));
    fixture.click(cx, "typing-history-export");
    cx.simulate_new_path_selection(|_| Some("chosen.csv".into()));
    fixture.frame(cx);
    assert_eq!(fixture.services.called("export"), ["export chosen.csv"]);
    let csv = lock(&fixture.services.csv).clone();
    assert_eq!(csv.lines().count(), 3, "{csv}");
    fixture.click(cx, "typing-history-close");
    assert!(!fixture.exists(cx, "typing-history-export"));
    fixture.keys(cx, "a");
    assert_eq!(fixture.input(cx), (0, "a".to_owned()));
}

#[gpui_kit::test]
fn a_deleted_result_reaches_the_store_at_once(cx: &mut TestAppContext) {
    let fixture = history(cx, started());
    fixture.click(cx, button("typing-history-delete", 0));
    assert!(fixture.kept.calls("delete").is_empty(), "it asks first");
    fixture.click(cx, button("typing-history-delete-cancel", 0));
    assert_eq!(rows(&fixture, cx), 2);
    fixture.click(cx, button("typing-history-delete", 0));
    fixture.click(cx, button("typing-history-delete-confirm", 0));
    assert_eq!(fixture.kept.calls("delete"), [format!("delete uid {FIRST}")]);
    assert_eq!(rows(&fixture, cx), 1);
}

#[gpui_kit::test]
fn a_new_name_reaches_the_store_at_once(cx: &mut TestAppContext) {
    let fixture = history(cx, started());
    fixture.click(cx, button("typing-history-rename", 1));
    fixture.keys(cx, "x enter");
    assert_eq!(fixture.kept.calls("rename"), ["rename warmx"]);
    assert!(fixture.exists(cx, button("typing-history-rename", 1)), "the history stays open");
    // Saving without a change writes nothing.
    fixture.click(cx, button("typing-history-rename", 1));
    fixture.click(cx, "typing-name-save");
    assert_eq!(fixture.kept.calls("rename").len(), 1);
    // Escape closes the dialog on top only.
    fixture.click(cx, button("typing-history-rename", 1));
    fixture.keys(cx, "escape");
    assert!(!fixture.exists(cx, "typing-name-save"));
    assert!(fixture.exists(cx, "typing-history-export"));
}

#[gpui_kit::test]
fn a_column_sorts_the_table(cx: &mut TestAppContext) {
    let fixture = history(cx, started());
    // By WPM, highest first and then lowest first.
    fixture.click(cx, button("typing-history-sort", 1));
    fixture.click(cx, button("typing-history-sort", 1));
    fixture.click(cx, button("typing-history-delete", 0));
    fixture.click(cx, button("typing-history-delete-confirm", 0));
    assert_eq!(fixture.kept.calls("delete"), [format!("delete uid {SECOND}")]);
}

#[gpui_kit::test]
fn the_analysis_reads_the_logs_of_its_runs(cx: &mut TestAppContext) {
    let fixture = history(cx, started());
    // The screen itself has read them once, for weak spot training.
    assert_eq!(fixture.services.called("run log"), ["run log run-1"]);
    fixture.click(cx, "typing-history-analysis");
    assert!(fixture.exists(cx, "typing-history-analysis-body"));
    assert!(fixture.exists(cx, "typing-history-missed"));
    assert_eq!(fixture.services.called("run log"), ["run log run-1", "run log run-1"]);
}

#[gpui_kit::test]
fn a_run_with_a_log_shows_its_timeline(cx: &mut TestAppContext) {
    let fixture = history(cx, started());
    fixture.click(cx, button("typing-history-timeline", 0));
    assert!(fixture.exists(cx, "typing-timeline-panel"));
    assert!(fixture.exists(cx, "typing-timeline-zoom"));
    assert!(fixture.exists(cx, "typing-timeline-missed"));
    fixture.keys(cx, "escape");
    assert!(!fixture.exists(cx, "typing-timeline-panel"));
    assert!(fixture.exists(cx, "typing-history-export"));
}

#[gpui_kit::test]
fn a_run_asked_for_opens_over_the_history(cx: &mut TestAppContext) {
    let fixture = open_with(cx, started(), false);
    fixture.ime(cx, |screen, _, cx| screen.show_run_timeline("run-gone", cx));
    assert!(fixture.exists(cx, "typing-timeline-error"));
}

#[gpui_kit::test]
fn a_finished_run_without_a_log_says_what_would_record_one(cx: &mut TestAppContext) {
    let timed = r#"{"mode":"time","duration":15}"#;
    let fixture = open_with(cx, setup(timed, "t", r#""abc""#), false);
    fixture.keys(cx, "a b c space");
    fixture.advance(cx, 16);
    assert_eq!(fixture.status(cx), RunStatus::Finished);
    assert!(fixture.exists(cx, "typing-timeline-hint"));
    assert!(!fixture.exists(cx, "typing-timeline-panel"));
}

#[gpui_kit::test]
fn the_view_only_mode_shows_a_menu_on_a_click(cx: &mut TestAppContext) {
    let mut start = setup(WORDS, "t", r#""abc""#);
    start.setup.host.view_only = true;
    start.setup.host.recording_active = true;
    lock(&start.services.heat)
        .insert("0,0".to_owned(), pipette_typing_test::heatmap::HeatmapCell { total: 3., tap: 0., hold: 0. });
    let fixture = open_with(cx, start, false);
    let asked = Rc::new(RefCell::new(Vec::new()));
    let seen = Rc::clone(&asked);
    cx.update(|cx| {
        cx.subscribe(&fixture.screen, move |_, event: &TypingScreenEvent, _| seen.borrow_mut().push(*event))
            .detach();
    });
    fixture.ime(cx, |screen, window, cx| {
        screen.set_board(Some((KeyboardProps::default(), "Layer 0".into(), 0)), window, cx);
        screen.set_analyze_available(true, cx);
    });
    assert!(!fixture.exists(cx, "typing-words"));
    assert!(!fixture.exists(cx, "typing-wpm"));
    assert!(!fixture.exists(cx, "typing-language"));
    assert!(fixture.exists(cx, "typing-keymap"));
    assert!(fixture.exists(cx, "typing-heatmap-legend"));
    assert_eq!(fixture.services.called("heat"), ["heat 0"]);
    assert!(!fixture.exists(cx, "typing-view-menu"));
    fixture.click(cx, "typing-view-only");
    assert!(fixture.exists(cx, "typing-view-menu"));
    // Listed where it does nothing too.
    assert!(fixture.exists(cx, "typing-view-opacity"));
    fixture.keys(cx, "escape");
    assert!(!fixture.exists(cx, "typing-view-menu"));
    fixture.click(cx, "typing-view-only");
    fixture.click(cx, "typing-view-analyze");
    fixture.click(cx, "typing-view-only");
    fixture.click(cx, "typing-view-exit");
    assert_eq!(*asked.borrow(), [TypingScreenEvent::ViewAnalytics, TypingScreenEvent::ExitViewOnly]);
}

#[gpui_kit::test]
fn leaving_the_view_only_mode_brings_the_test_back(cx: &mut TestAppContext) {
    let fixture = open(cx);
    let switch = |cx: &mut TestAppContext, view_only| {
        fixture.ime(cx, move |screen, _, cx| {
            let host = pipette_typing_test::host::HostOptions { view_only, ..Default::default() };
            screen.set_host_options(host, cx);
        });
    };
    switch(cx, true);
    assert!(!fixture.exists(cx, "typing-words"));
    switch(cx, false);
    assert!(fixture.exists(cx, "typing-words"));
}

#[gpui_kit::test]
fn an_export_that_cannot_be_written_is_told(cx: &mut TestAppContext) {
    let fixture = history(cx, started());
    let export = |cx: &mut TestAppContext, name: &'static str| {
        fixture.click(cx, "typing-history-export");
        cx.simulate_new_path_selection(move |_| Some(name.into()));
        fixture.frame(cx);
        fixture.exists(cx, "typing-history-export-error")
    };
    assert!(export(cx, "refused.csv"));
    assert!(!export(cx, "chosen.csv"));
}
