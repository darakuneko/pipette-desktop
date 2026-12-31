// SPDX-License-Identifier: GPL-2.0-or-later
//! The readable name of a result's condition, and the conditions of a list.

use indexmap::IndexMap;

use crate::history::comparison::result_condition_key;
use crate::results::TypingTestResult;

/// The " +punct +nums" part of the words and time labels.
fn toggle_suffix(result: &TypingTestResult, t: &dyn Fn(&str) -> String) -> String {
    let toggles = [
        (result.punctuation(), "editor.typingTest.history.conditionPunctuation"),
        (result.numbers(), "editor.typingTest.history.conditionNumbers"),
        (result.romaji_input(), "editor.typingTest.history.conditionRomaji"),
        (result.kana_input(), "editor.typingTest.history.conditionKana"),
        (result.weak_spot_training_mode(), "editor.typingTest.history.conditionWeakSpot"),
    ];
    toggles.iter().filter(|(on, _)| *on).map(|(_, key)| format!(" {}", t(key))).collect()
}

/// The label of a result's condition. `t` translates a key.
pub fn format_condition_label(result: &TypingTestResult, t: &dyn Fn(&str) -> String) -> String {
    let mode2 = result.mode2_text();
    let language = result.language().unwrap_or_default();
    match result.mode().unwrap_or("words") {
        "words" => {
            format!("{mode2} {} ({language}){}", t("editor.typingTest.mode.words"), toggle_suffix(result, t))
        }
        "time" => format!("{mode2}s ({language}){}", toggle_suffix(result, t)),
        "quote" => {
            let length = t(&format!("editor.typingTest.quoteLength.{mode2}"));
            format!("{length} {} ({language})", t("editor.typingTest.mode.quote"))
        }
        "fileImport" => match result.file_import_text_name().filter(|n| !n.is_empty()) {
            Some(name) => name.to_owned(),
            None => mode2,
        },
        "tatoeba" => {
            let raw = match result.get("mode2") {
                Some(_) => mode2,
                None => language.to_owned(),
            };
            let tatoeba = t("editor.typingTest.history.conditionTatoeba");
            match raw.split('|').collect::<Vec<_>>().as_slice() {
                [pack, pattern, count] => {
                    let unit = if *pattern == "lines" {
                        format!("{count} {}", t("editor.typingTest.mode.lines"))
                    } else {
                        format!("{count}s")
                    };
                    format!("{tatoeba} {unit} ({pack})")
                }
                _ => format!("{tatoeba} ({raw})"),
            }
        }
        _ => String::new(),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DistinctCondition {
    pub key: String,
    pub label: String,
    pub results: Vec<TypingTestResult>,
}

/// The conditions of the results, in the order they first appear (the most
/// recently run first, for a list newest first).
pub fn derive_distinct_conditions(
    results: &[TypingTestResult],
    t: &dyn Fn(&str) -> String,
) -> Vec<DistinctCondition> {
    let mut conditions: IndexMap<String, DistinctCondition> = IndexMap::new();
    for result in results {
        let key = result_condition_key(result);
        conditions
            .entry(key.clone())
            .or_insert_with(|| DistinctCondition {
                key,
                label: format_condition_label(result, t),
                results: Vec::new(),
            })
            .results
            .push(result.clone());
    }
    conditions.into_values().collect()
}
