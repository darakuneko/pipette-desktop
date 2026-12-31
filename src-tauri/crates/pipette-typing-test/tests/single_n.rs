// SPDX-License-Identifier: GPL-2.0-or-later
//! A word-final ん typed with a single "n", keystroke by keystroke, against
//! the cases written by the TypeScript engine's tests
//! (`src/renderer/typing-test/__tests__/romaji-single-n-fixture.test.ts`),
//! which both implementations answer alike.

mod common;

use common::*;
use pipette_js_json::{JsString, Object, Value};
use pipette_typing_test::config::TypingTestConfig;
use pipette_typing_test::expected_char::{derive_expected_char, derive_mistake_key, keystroke_word_index};
use pipette_typing_test::romaji::input::{
    build_romaji_guide_progress, build_romaji_words_table, process_romaji_key,
};
use pipette_typing_test::run_state::{RunContext, RunStatus, TypingTestState};
use pipette_typing_test::words::library::TextLibrary;
use pipette_typing_test::words::supply::WordsForConfig;

const LANGUAGE: &str = "japanese_hiragana";

struct NoDraws;

impl pipette_typing_test::entropy::Entropy for NoDraws {
    fn random(&mut self) -> f64 {
        0.0
    }

    fn run_id(&mut self) -> String {
        "run".into()
    }
}

fn object(entries: Vec<(&str, Value)>) -> Value {
    Value::Object(entries.into_iter().filter(|(_, v)| *v != Value::Null).collect::<Object>())
}

fn text_value(value: Option<JsString>) -> Value {
    value.map_or(Value::Null, Value::String)
}

/// The state after a key, as the cases write it.
fn snapshot(state: &TypingTestState, config: &TypingTestConfig) -> Vec<(&'static str, Value)> {
    let guide = build_romaji_guide_progress(config, LANGUAGE, state).map_or(Value::Null, |guide| {
        object(vec![
            ("typed", Value::String(guide.typed)),
            ("remaining", Value::String(guide.remaining)),
            ("nextWordDue", if guide.next_word_due { Value::Bool(true) } else { Value::Null }),
        ])
    });
    let finished = state.status == RunStatus::Finished;
    let expected = (!finished).then(|| derive_expected_char(state, config, LANGUAGE, None)).flatten();
    vec![
        ("wordIndex", Value::Number(state.current_word_index as f64)),
        ("input", Value::String(state.romaji_keystrokes.clone())),
        ("correct", Value::Number(state.correct_chars)),
        ("incorrect", Value::Number(state.incorrect_chars)),
        ("mistakes", Value::Object(state.mistakes.clone())),
        // A finished run keeps its `null` guide, as the cases do.
        ("guide", guide),
        ("expected", text_value(expected)),
        ("finished", Value::Bool(finished)),
    ]
}

fn guide_words(state: &TypingTestState, config: &TypingTestConfig) -> Value {
    let table = build_romaji_words_table(config, LANGUAGE, state).expect("table");
    Value::Array(table.iter().cloned().map(Value::String).collect())
}

/// Without the `null`s, which stand for what is left out.
fn present(value: &Value) -> Value {
    match value {
        Value::Object(o) => Value::Object(
            o.iter().filter(|(_, v)| **v != Value::Null).map(|(k, v)| (k.clone(), present(v))).collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(present).collect()),
        other => other.clone(),
    }
}

#[test]
fn a_single_final_n_is_taken_as_the_typescript_engine_takes_it() {
    let data = pipette_js_json::parse(include_str!("fixtures/romaji-single-n.json")).expect("json");
    let cases = array(get(&data, "cases"));
    assert!(cases.len() >= 40);
    let mut differences = Vec::new();
    for case in cases {
        let name = text(get(case, "name"));
        let config = TypingTestConfig::from_value(get(case, "config")).expect("config");
        let mut library = TextLibrary::new();
        let refill = Value::Array(vec![get(case, "refillWord").clone()]);
        assert!(library.insert_language(LANGUAGE, &object(vec![("words", refill)])));
        let words = WordsForConfig {
            words: strings(get(case, "words")),
            line_breaks: array(get(case, "lineBreaks")).iter().map(|n| number(n) as usize).collect(),
            romaji_capable: true,
            ..WordsForConfig::default()
        };
        let mut state = TypingTestState::fresh(words, RunStatus::Waiting, None, "run".into());
        let mut expect = |step: &str, want: &Value, got: Value| {
            let (want, got) = (present(want), present(&got));
            let keys = want.as_object().into_iter().chain(got.as_object()).flat_map(Object::keys);
            for key in keys.map(|k| k.to_string_lossy()).collect::<std::collections::BTreeSet<_>>() {
                if key != "key" && get(&want, &key) != get(&got, &key) {
                    differences.push(format!(
                        "{name} {step} {key}: want {} got {}",
                        pipette_js_json::stringify(get(&want, &key)),
                        pipette_js_json::stringify(get(&got, &key)),
                    ));
                }
            }
        };
        expect("start", get(case, "start"), object(snapshot(&state, &config)));
        assert_eq!(guide_words(&state, &config), *get(case, "guideWords"), "{name}");
        for (index, step) in array(get(case, "steps")).iter().enumerate() {
            let key = text(get(step, "key"));
            let running = state.status != RunStatus::Finished;
            let keystroke = (key != "Enter" && running).then(|| {
                let word = keystroke_word_index(&state, &config, LANGUAGE, key);
                let expected = derive_expected_char(&state, &config, LANGUAGE, Some(key));
                let mistake = derive_mistake_key(&state, &config, LANGUAGE, Some(key));
                object(vec![
                    ("wordIndex", Value::Number(word as f64)),
                    ("expected", text_value(expected)),
                    ("mistakeKey", text_value(mistake)),
                ])
            });
            let word_count = state.words.len();
            if running {
                let mut draws = NoDraws;
                let mut context = RunContext::new(at(1.0), &library, &mut draws);
                process_romaji_key(&mut state, key, &config, LANGUAGE, &mut context);
            }
            let mut got = snapshot(&state, &config);
            got.push(("keystroke", keystroke.unwrap_or(Value::Null)));
            // The whole run's guide only changes when a refill lengthens it.
            if state.words.len() != word_count {
                got.push(("guideWords", guide_words(&state, &config)));
            }
            expect(&format!("step {index} {key}"), step, object(got));
        }
    }
    assert!(differences.is_empty(), "{} differences:\n{}", differences.len(), differences.join("\n"));
}
