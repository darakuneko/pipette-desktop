// SPDX-License-Identifier: GPL-2.0-or-later
//! The settings panel of the typing test screen and its dialogs.

mod typing_support;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{ElementId, TestAppContext};
use pipette_js_json::Value;
use pipette_typing_test::config::{Mode, TypingTestConfig};
use pipette_typing_test::run_state::RunStatus;
use typing_support::screen::{Fixture, WORDS, open, open_with, setup};
use typing_support::{json, lock};

fn button(id: &'static str, at: usize) -> ElementId {
    ElementId::from((id, at))
}

fn part(id: &'static str, name: &'static str) -> ElementId {
    pipette_ui::components::child_id(&id.into(), name)
}

fn config(fixture: &Fixture, cx: &mut TestAppContext) -> TypingTestConfig {
    fixture.read(cx, |host| host.config().clone())
}

fn stored(fixture: &Fixture, key: &str) -> Value {
    fixture.kept.setting(key).expect("a written setting")
}

#[gpui_kit::test]
fn the_panel_changes_the_config_and_stores_it(cx: &mut TestAppContext) {
    let fixture = open(cx);
    // Time, then punctuation, then quote.
    fixture.click(cx, button("typing-pattern", 1));
    fixture.click(cx, "typing-punctuation");
    let time = config(&fixture, cx);
    assert_eq!(time.mode, Mode::Time { duration: 30.0 });
    assert!(time.punctuation);
    assert_eq!(stored(&fixture, "typingTestConfig"), time.to_value());
    assert_eq!(stored(&fixture, "typingTestMonkeytypeConfig"), time.to_value());
    fixture.click(cx, button("typing-duration", 120));
    assert_eq!(config(&fixture, cx).mode, Mode::Time { duration: 120.0 });
    fixture.click(cx, button("typing-pattern", 2));
    fixture.click(cx, button("typing-pattern", 0));
    let words = config(&fixture, cx);
    assert!(words.punctuation, "the toggles come back after quote");
    // The buttons leave the keys with the test.
    fixture.keys(cx, "a");
    assert_eq!(fixture.input(cx), (0, "a".to_owned()));
}

#[gpui_kit::test]
fn the_display_switches_are_stored(cx: &mut TestAppContext) {
    let fixture = open(cx);
    fixture.click(cx, part("typing-show-stats", "toggle"));
    assert_eq!(stored(&fixture, "typingTestHideStatsRow"), Value::Bool(true));
    assert!(!fixture.exists(cx, "typing-wpm"));
    fixture.click(cx, part("typing-save-unnamed", "toggle"));
    assert_eq!(stored(&fixture, "typingTestSaveUnnamed"), Value::Bool(false));
    fixture.click(cx, "typing-panel-toggle");
    assert_eq!(stored(&fixture, "typingTestSettingsPanelOpen"), Value::Bool(false));
    assert!(!fixture.exists(cx, "typing-language"));
}

#[gpui_kit::test]
fn typing_draws_neither_the_panel_nor_the_words_again(cx: &mut TestAppContext) {
    let fixture = open(cx);
    let drawn = fixture.screen.read_with(cx, |screen, cx| (screen.panel_updates(cx), screen.layouts_built()));
    fixture.keys(cx, "a b c space a");
    let after = fixture.screen.read_with(cx, |screen, cx| (screen.panel_updates(cx), screen.layouts_built()));
    assert_eq!(after, drawn);
}

#[gpui_kit::test]
fn a_word_list_is_chosen_and_downloaded_from_the_dialog(cx: &mut TestAppContext) {
    let start = setup(WORDS, "t", r#""abc""#);
    lock(&start.services.lists).insert(
        "monkeytype",
        vec![
            json(r#"{"name":"t","wordCount":1,"status":"downloaded"}"#),
            json(r#"{"name":"french","wordCount":200,"status":"not-downloaded"}"#),
        ],
    );
    lock(&start.services.packs).insert("french".into(), json(r#"{"words":["oui"]}"#));
    let fixture = open_with(cx, start, false);
    fixture.click(cx, "typing-language");
    // The keys go to the dialog's search, not to the test.
    fixture.keys(cx, "f r e");
    assert_eq!(fixture.input(cx), (0, String::new()));
    // "Available", then french.
    fixture.click(cx, button("typing-language-download", 1));
    assert_eq!(fixture.services.called("download"), ["download monkeytype french"]);
    fixture.click(cx, button("typing-language-row", 1));
    assert_eq!(fixture.read(cx, |host| host.language().to_owned()), "french");
    assert_eq!(fixture.read(cx, |host| host.state().words[0].to_string_lossy().into_owned()), "oui");
    assert_eq!(stored(&fixture, "typingTestLanguage"), Value::from("french"));
    assert!(!fixture.exists(cx, "typing-language-close"));
    // The keys are back with the test.
    fixture.keys(cx, "o");
    assert_eq!(fixture.input(cx), (0, "o".to_owned()));
}

fn record(id: &str) -> Value {
    json(&format!(
        r#"{{"meta":{{"id":"{id}","name":"Text {id}","wordCount":2,"lineCount":1}},"data":{{"name":"Text","text":"ab cd"}}}}"#
    ))
}

#[gpui_kit::test]
fn an_imported_text_is_chosen_and_deleting_it_goes_back(cx: &mut TestAppContext) {
    let start = setup(WORDS, "t", r#""abc""#);
    lock(&start.services.records).push(record("a"));
    let services = std::sync::Arc::clone(&start.services);
    let fixture = open_with(cx, start, false);
    fixture.click(cx, "typing-language");
    fixture.click(cx, "typing-language-tab-import");
    fixture.click(cx, button("typing-language-row", 0));
    assert_eq!(config(&fixture, cx).mode, Mode::FileImport { text_id: "a".into() });
    assert_eq!(fixture.read(cx, |host| host.state().words.len()), 2);
    // Back to the config used before is what choosing a word list does.
    assert_eq!(
        stored(&fixture, "typingTestMonkeytypeConfig"),
        json(r#"{"mode":"words","wordCount":15,"punctuation":false,"numbers":false}"#)
    );

    fixture.click(cx, "typing-language");
    fixture.click(cx, button("typing-language-delete", 0));
    assert_eq!(services.called("delete text"), ["delete text a"]);
    fixture.click(cx, "typing-language-close");
    assert_eq!(config(&fixture, cx), TypingTestConfig::default());
    assert_eq!(fixture.read(cx, |host| host.language().to_owned()), "english");
}

#[gpui_kit::test]
fn a_taken_name_asks_before_it_is_overwritten(cx: &mut TestAppContext) {
    let start = setup(WORDS, "t", r#""abc""#);
    *lock(&start.services.import) =
        Some(json(r#"{"success":false,"errorCode":"DUPLICATE_NAME","error":"Old"}"#));
    let fixture = open_with(cx, start, false);
    fixture.click(cx, "typing-language");
    fixture.click(cx, "typing-language-tab-import");
    fixture.click(cx, "typing-import");
    cx.simulate_path_prompt_response(|_| Some(vec!["notes.txt".into()]));
    fixture.frame(cx);
    assert_eq!(fixture.services.called("import"), ["import notes.txt"]);
    assert!(!fixture.exists(cx, "typing-import"));
    fixture.click(cx, "typing-import-overwrite");
    assert_eq!(fixture.services.called("confirm"), ["confirm"]);
    assert!(fixture.exists(cx, "typing-import"));
}

#[gpui_kit::test]
fn the_japanese_input_dialog_switches_the_method(cx: &mut TestAppContext) {
    let start = setup(r#"{"mode":"words","wordCount":15}"#, "japanese_hiragana", r#""ねこ""#);
    let fixture = open_with(cx, start, false);
    assert!(fixture.exists(cx, "typing-guide"));
    fixture.click(cx, "typing-japanese");
    // Kana, then Enter at line ends off.
    fixture.click(cx, button("typing-method", 1));
    fixture.click(cx, part("typing-line-end-enter", "toggle"));
    let kana = config(&fixture, cx);
    let detail = kana.romaji.clone().expect("romaji settings");
    assert_eq!(detail.line_end_enter, Some(false));
    assert_eq!(stored(&fixture, "typingTestConfig"), kana.to_value());
    fixture.click(cx, button("typing-method", 2));
    assert_eq!(config(&fixture, cx).romaji_input, Some(false));
    assert!(!fixture.exists(cx, "typing-guide"));
    fixture.click(cx, "typing-romaji-close");
    fixture.keys(cx, "a");
    assert_eq!(fixture.status(cx), RunStatus::Running);
}

#[gpui_kit::test]
fn the_weak_spot_dialog_stores_a_changed_threshold(cx: &mut TestAppContext) {
    let fixture = open(cx);
    fixture.click(cx, "typing-weak-spot");
    fixture.click(cx, button("typing-weak-miss", 0));
    let detail = config(&fixture, cx).weak_spot.expect("settings");
    assert_eq!(detail.miss_threshold, Some(1.0));
    fixture.click(cx, "typing-weak-reset");
    assert_eq!(config(&fixture, cx).weak_spot, None);
}

fn result(date: &str, wpm: u32) -> Value {
    json(&format!(
        r#"{{"date":"{date}","wpm":{wpm},"accuracy":90,"wordCount":15,"correctChars":9,"incorrectChars":1,"durationSeconds":10,"mode":"words","mode2":15,"language":"t","keyboardName":"Other"}}"#
    ))
}

#[gpui_kit::test]
fn a_comparison_baseline_is_chosen_and_shown(cx: &mut TestAppContext) {
    let mut start = setup(WORDS, "t", r#""abc""#);
    start.setup.prefs.history =
        [result("2026-01-01T00:00:00.000Z", 40), result("2026-02-01T00:00:00.000Z", 30)]
            .iter()
            .filter_map(pipette_typing_test::results::TypingTestResult::from_value)
            .collect();
    lock(&start.services.results).push(result("2026-03-01T00:00:00.000Z", 80));
    let fixture = open_with(cx, start, false);
    fixture.click(cx, "typing-comparison");
    // Off is the last of the list, under the chosen result.
    let top = |cx: &mut TestAppContext, kind| {
        fixture.with(cx, |window, _| window.find(button("typing-compare-kind", kind)).bounds().top())
    };
    assert!(top(cx, 0) > top(cx, 4) && top(cx, 4) > top(cx, 1));
    // Best.
    fixture.click(cx, button("typing-compare-kind", 2));
    fixture.click(cx, "typing-compare-save");
    let baselines = stored(&fixture, "typingTestComparisonBaselines");
    let chosen = baselines.as_object().and_then(|o| o.iter().next()).map(|(_, v)| v.clone());
    assert_eq!(chosen, Some(json(r#"{"kind":"best"}"#)));
    let best = fixture.screen.update(cx, |screen, _| screen.compared_wpm());
    assert_eq!(best, Some(40.0));

    fixture.click(cx, "typing-comparison");
    fixture.click(cx, button("typing-compare-kind", 4));
    fixture.click(cx, button("typing-compare-pin", 0));
    fixture.click(cx, "typing-compare-save");
    let pinned = fixture.screen.update(cx, |screen, _| screen.compared_wpm());
    assert_eq!(pinned, Some(80.0));
}

#[gpui_kit::test]
fn a_resumed_text_keeps_its_japanese_input(cx: &mut TestAppContext) {
    let kana = r#"{"mode":"fileImport","textId":"a","romajiInput":true,"romaji":{"inputMethod":"kana","lineEndEnter":false}}"#;
    let start = setup(kana, "t", r#""abc""#);
    lock(&start.services.records).push(json(
        r#"{"meta":{"id":"a","name":"A","romajiCapable":true},"data":{"name":"A","text":"ねこ いぬ"}}"#,
    ));
    let fixture = open_with(cx, start, false);
    let before = config(&fixture, cx);
    // The kana keys of ね and こ.
    fixture.screen.update(cx, |screen, cx| {
        for (key, code) in [(",", 59), ("b", 56)] {
            let keystroke = gpui_kit::Keystroke {
                key: key.into(),
                key_char: Some(key.into()),
                ..gpui_kit::Keystroke::default()
            };
            screen.take_key(&keystroke, Default::default(), Some(code), false, cx);
        }
    });
    fixture.frame(cx);
    fixture.click(cx, "typing-pause");
    fixture.click(cx, "typing-resume");
    fixture.click(cx, "typing-resume-resume");
    assert_eq!(fixture.status(cx), RunStatus::Running);
    assert_eq!(config(&fixture, cx), before);
    assert!(fixture.exists(cx, "typing-guide"));
}

#[gpui_kit::test]
fn the_aozora_catalog_is_read_once_until_its_dataset_is_updated(cx: &mut TestAppContext) {
    let fixture = open(cx);
    let open_catalog = |cx: &mut TestAppContext| {
        fixture.click(cx, "typing-language");
        fixture.click(cx, "typing-language-tab-aozora");
    };
    open_catalog(cx);
    assert_eq!(fixture.services.called("list aozora").len(), 1);
    fixture.click(cx, "typing-language-close");
    open_catalog(cx);
    assert_eq!(fixture.services.called("list aozora").len(), 1);
    fixture.click(cx, "typing-language-close");
    fixture.services.updates.store(true, std::sync::atomic::Ordering::SeqCst);
    open_catalog(cx);
    fixture.click(cx, "typing-dataset-update");
    assert_eq!(fixture.services.called("list aozora").len(), 2);
}

/// The quote lengths stand on one line each, the longer word taking the room.
#[gpui_kit::test]
fn the_quote_lengths_do_not_wrap(cx: &mut TestAppContext) {
    let quote = r#"{"mode":"quote","quoteLength":"medium"}"#;
    let fixture = open_with(cx, setup(quote, "t", r#""abc""#), false);
    let width = |cx: &mut TestAppContext, at| {
        fixture.with(cx, |window, _| window.find(button("typing-quote", at)).bounds().size.width)
    };
    let (short, medium, all) = (width(cx, 0), width(cx, 1), width(cx, 3));
    assert!(medium > all, "{short:?} {medium:?} {all:?}");
}

/// A catalog's tab opens with the keys in its search field.
#[gpui_kit::test]
fn a_catalog_tab_opens_in_its_search_field(cx: &mut TestAppContext) {
    let fixture = open(cx);
    fixture.click(cx, "typing-language");
    for tab in ["typing-language-tab-tatoeba", "typing-language-tab-aozora", "typing-language-tab-existing"] {
        fixture.click(cx, tab);
        let focused = fixture.with(cx, |window, _| window.find("typing-language-search").focused());
        assert_eq!(focused, Some(true), "{tab}");
    }
}
