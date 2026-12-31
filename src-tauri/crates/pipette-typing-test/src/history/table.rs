// SPDX-License-Identifier: GPL-2.0-or-later
//! The History table: the source tabs and their filters, sorting, the CSV
//! export and the accuracy trend.

use std::cmp::Ordering;
use std::collections::HashMap;

use indexmap::IndexMap;
use pipette_js_json::Value;

use crate::config::string_enum;
use crate::js;
use crate::results::{TypingTestResult, format_kspc};

string_enum!(HistoryTab {
    Monkeytype => "monkeytype",
    Tatoeba => "tatoeba",
    Aozora => "aozora",
    Text => "text",
});

string_enum!(ModeFilter {
    All => "all",
    Words => "words",
    Time => "time",
    Quote => "quote",
});

string_enum!(SortColumn {
    Date => "date",
    Wpm => "wpm",
    Kpm => "kpm",
    Accuracy => "accuracy",
    AvgHold => "avgHold",
    Mode => "mode",
    Duration => "duration",
});

string_enum!(SortDirection {
    Asc => "asc",
    Desc => "desc",
});

/// The rows the table shows.
pub const MAX_TABLE_ROWS: usize = 20;

/// The provider of each imported text that has one (`source.provider`), by
/// text id.
pub type TextSources = HashMap<String, String>;

fn is_aozora(sources: &TextSources, id: &str) -> bool {
    sources.get(id).is_some_and(|provider| provider == "aozora")
}

/// The tab a result is listed under. A text that is gone counts as an
/// imported file, as does the older `custom` mode.
pub fn classify_result_tab(result: &TypingTestResult, sources: &TextSources) -> HistoryTab {
    match result.mode() {
        Some("tatoeba") => HistoryTab::Tatoeba,
        Some("fileImport") if is_aozora(sources, &result.mode2_text()) => HistoryTab::Aozora,
        Some("fileImport" | "custom") => HistoryTab::Text,
        _ => HistoryTab::Monkeytype,
    }
}

/// An entry of the text filter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextChoice {
    pub id: String,
    pub name: String,
}

/// The imported texts of a tab, in the order their results appear.
pub fn file_import_texts(
    results: &[TypingTestResult],
    tab: HistoryTab,
    sources: &TextSources,
) -> Vec<TextChoice> {
    if !matches!(tab, HistoryTab::Aozora | HistoryTab::Text) {
        return Vec::new();
    }
    let mut seen: IndexMap<String, String> = IndexMap::new();
    for result in results.iter().filter(|r| r.mode() == Some("fileImport")) {
        let id = result.mode2_text();
        if is_aozora(sources, &id) == (tab == HistoryTab::Aozora) {
            let name = result.file_import_text_name().map_or_else(|| id.clone(), str::to_owned);
            seen.entry(id).or_insert(name);
        }
    }
    seen.into_iter().map(|(id, name)| TextChoice { id, name }).collect()
}

/// The rows of a tab after its filter. `text_filter` is a text id or `all`;
/// an id that is not one of the tab's texts counts as `all`. Returns the
/// rows and the text filter used.
pub fn filter_tab_results(
    results: &[TypingTestResult],
    tab: HistoryTab,
    mode_filter: ModeFilter,
    text_filter: &str,
    sources: &TextSources,
) -> (Vec<TypingTestResult>, String) {
    let texts = file_import_texts(results, tab, sources);
    let text =
        if text_filter == "all" || texts.iter().any(|c| c.id == text_filter) { text_filter } else { "all" };
    let keep = |r: &TypingTestResult| {
        classify_result_tab(r, sources) == tab
            && match tab {
                HistoryTab::Aozora | HistoryTab::Text => text == "all" || r.mode2_text() == text,
                HistoryTab::Monkeytype => {
                    mode_filter == ModeFilter::All || r.mode().unwrap_or("words") == mode_filter.as_str()
                }
                HistoryTab::Tatoeba => true,
            }
    };
    (results.iter().filter(|r| keep(r)).cloned().collect(), text.to_owned())
}

/// The slug of an export's file name.
pub fn export_filter_slug(
    tab: HistoryTab,
    mode_filter: ModeFilter,
    text_filter: &str,
    texts: &[TextChoice],
) -> String {
    match tab {
        HistoryTab::Aozora | HistoryTab::Text if text_filter != "all" => {
            let name = texts.iter().find(|c| c.id == text_filter).map(|c| c.name.as_str());
            let name = name.filter(|n| !n.is_empty()).unwrap_or(text_filter);
            format!("{}-{name}", tab.as_str())
        }
        HistoryTab::Aozora | HistoryTab::Text | HistoryTab::Tatoeba => tab.as_str().to_owned(),
        HistoryTab::Monkeytype if mode_filter == ModeFilter::All => "monkeytype".to_owned(),
        HistoryTab::Monkeytype => format!("monkeytype-{}", mode_filter.as_str()),
    }
}

/// What the Mode column shows for every mode but tatoeba.
pub fn mode_detail(result: &TypingTestResult) -> String {
    match (result.mode(), result.file_import_text_name()) {
        (Some("fileImport"), Some(name)) => name.to_owned(),
        _ => result.mode2_text(),
    }
}

fn compare_column(a: &TypingTestResult, b: &TypingTestResult, column: SortColumn) -> Ordering {
    let by = js::cmp_numbers;
    match column {
        SortColumn::Date => by(a.date_ms().unwrap_or(f64::NAN), b.date_ms().unwrap_or(f64::NAN)),
        SortColumn::Wpm => by(a.wpm(), b.wpm()),
        SortColumn::Kpm => by(a.kpm(), b.kpm()),
        SortColumn::Accuracy => by(a.accuracy(), b.accuracy()),
        SortColumn::AvgHold => by(a.avg_hold_ms().unwrap_or(-1.0), b.avg_hold_ms().unwrap_or(-1.0)),
        SortColumn::Mode => {
            let text = |r: &TypingTestResult| format!("{}{}", r.mode().unwrap_or_default(), mode_detail(r));
            js::locale_compare(&text(a), &text(b))
        }
        SortColumn::Duration => by(a.duration_seconds(), b.duration_seconds()),
    }
}

/// The table's rows in order, at most [`MAX_TABLE_ROWS`].
pub fn sort_results(
    rows: &[TypingTestResult],
    column: SortColumn,
    direction: SortDirection,
) -> Vec<TypingTestResult> {
    let mut sorted = rows.to_vec();
    sorted.sort_by(|a, b| {
        let order = compare_column(a, b, column);
        if direction == SortDirection::Asc { order } else { order.reverse() }
    });
    sorted.truncate(MAX_TABLE_ROWS);
    sorted
}

pub const CSV_HEADERS: [&str; 24] = [
    "date",
    "name",
    "wpm",
    "kpm",
    "accuracy",
    "kspc",
    "avgHoldMs",
    "wordCount",
    "correctChars",
    "incorrectChars",
    "durationSeconds",
    "rawWpm",
    "mode",
    "mode2",
    "fileImportTextName",
    "language",
    "punctuation",
    "numbers",
    "consistency",
    "isPb",
    "errorSubstitutions",
    "errorOmissions",
    "errorInsertions",
    "errorTargetChars",
];

/// A CSV field. Leading blanks are dropped, a field that a spreadsheet would
/// read as a formula gets a quote mark in front, and one with a comma, quote
/// or newline is quoted.
pub fn escape_csv_field(value: Option<&Value>) -> String {
    let text = match value {
        None | Some(Value::Null) => String::new(),
        value => pipette_js_json::js_string(value),
    };
    let mut text = text.trim_start_matches(['\t', '\r', '\n', ' ']).to_owned();
    if text.starts_with(['=', '+', '-', '@']) {
        text.insert(0, '\'');
    }
    if text.contains([',', '"', '\n']) { format!("\"{}\"", text.replace('"', "\"\"")) } else { text }
}

pub fn build_csv(headers: &[&str], rows: &[Vec<Option<Value>>]) -> String {
    let mut lines = vec![headers.join(",")];
    lines.extend(
        rows.iter().map(|row| row.iter().map(|v| escape_csv_field(v.as_ref())).collect::<Vec<_>>().join(",")),
    );
    lines.join("\n")
}

/// The exported table of results.
pub fn build_results_csv(results: &[TypingTestResult]) -> String {
    let rows: Vec<Vec<Option<Value>>> = results
        .iter()
        .map(|r| {
            CSV_HEADERS
                .iter()
                .map(|&key| match key {
                    "kpm" => Some(Value::Number(r.kpm())),
                    "kspc" => Some(Value::from(r.kspc().map(format_kspc).unwrap_or_default())),
                    "avgHoldMs" => Some(
                        r.avg_hold_ms().map_or_else(|| Value::from(""), |ms| Value::Number(js::round(ms))),
                    ),
                    _ => r.0.get(key).cloned(),
                })
                .collect()
        })
        .collect();
    build_csv(&CSV_HEADERS, &rows)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AccuracyPoint {
    pub timestamp_ms: f64,
    pub accuracy: f64,
}

const Y_AXIS_FLOOR_STEP: f64 = 5.0;

/// The accuracy points oldest first, and the bottom of the chart's axis.
pub fn accuracy_trend(results: &[TypingTestResult]) -> (Vec<AccuracyPoint>, f64) {
    let mut points: Vec<AccuracyPoint> = results
        .iter()
        .map(|r| AccuracyPoint { timestamp_ms: r.date_ms().unwrap_or(f64::NAN), accuracy: r.accuracy() })
        .collect();
    points.sort_by(|a, b| js::cmp_numbers(a.timestamp_ms, b.timestamp_ms));
    let lowest = points.iter().map(|p| p.accuracy).reduce(js::min).unwrap_or(0.0);
    let floor = js::max(0.0, (lowest / Y_AXIS_FLOOR_STEP).floor() * Y_AXIS_FLOOR_STEP);
    (points, floor)
}
