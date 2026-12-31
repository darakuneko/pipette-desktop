// SPDX-License-Identifier: GPL-2.0-or-later
//! The entries of the language dialog's lists, read from the values the
//! stores give, and which of them each tab shows.

use pipette_js_json::Value;
use pipette_typing_test::config::ROMAJI_INPUT_LANGUAGES;
use pipette_typing_test::kana_initial::{kana_row_of, normalize_kana_initial};

fn get<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    value.as_object().and_then(|o| o.get(key))
}

fn text(value: &Value, key: &str) -> Option<String> {
    get(value, key).and_then(Value::as_str).map(str::to_owned)
}

fn number(value: &Value, key: &str) -> Option<f64> {
    match get(value, key) {
        Some(Value::Number(n)) => Some(*n),
        _ => None,
    }
}

fn flag(value: &Value, key: &str) -> bool {
    matches!(get(value, key), Some(Value::Bool(true)))
}

/// A word list or sentence pack.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Pack {
    pub name: String,
    /// Words, or sentences for a sentence pack.
    pub count: f64,
    pub downloaded: bool,
    /// A downloaded one that can be deleted: not the bundled one.
    pub deletable: bool,
    pub right_to_left: bool,
}

impl Pack {
    pub(super) fn from_value(value: &Value) -> Option<Self> {
        let status = text(value, "status")?;
        Some(Self {
            name: text(value, "name")?,
            count: number(value, "wordCount").unwrap_or(0.),
            downloaded: status != "not-downloaded",
            deletable: status == "downloaded",
            right_to_left: flag(value, "rightToLeft"),
        })
    }

    pub(super) fn romaji(&self) -> bool {
        ROMAJI_INPUT_LANGUAGES.contains(&self.name.as_str())
    }

    pub(super) fn shown_name(&self) -> String {
        self.name.replace('_', " ")
    }
}

/// An imported text.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Text {
    pub id: String,
    pub name: String,
    pub words: f64,
    pub lines: Option<f64>,
    pub romaji: bool,
    /// The catalog a text came from, with its id there.
    pub source: Option<(String, String)>,
}

impl Text {
    /// `None` also for a deleted text.
    pub(super) fn from_value(value: &Value) -> Option<Self> {
        if !matches!(get(value, "deletedAt"), None | Some(Value::Null)) {
            return None;
        }
        let source = get(value, "source").and_then(|s| Some((text(s, "provider")?, text(s, "workId")?)));
        Some(Self {
            id: text(value, "id")?,
            name: text(value, "name")?,
            words: number(value, "wordCount").unwrap_or(0.),
            lines: number(value, "lineCount"),
            romaji: flag(value, "romajiCapable"),
            source,
        })
    }

    /// Words, or lines for text without spaces, where each line is one word.
    pub(super) fn size(&self) -> (bool, f64) {
        match self.lines {
            Some(lines) if self.words <= lines => (false, lines),
            _ => (true, self.words),
        }
    }
}

/// A work of the Aozora catalog.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Work {
    pub id: String,
    pub title: String,
    pub author: String,
    /// The estimated characters.
    pub chars: f64,
    /// The title and author in lower case.
    haystack: String,
    /// The first kana of the author's name.
    initial: Option<char>,
}

impl Work {
    pub(super) fn from_value(value: &Value) -> Option<Self> {
        let id = text(value, "name")?;
        let title = text(value, "title").unwrap_or_else(|| id.clone());
        let author = text(value, "author").unwrap_or_default();
        let initial = text(value, "authorKana")
            .and_then(|kana| normalize_kana_initial(&kana))
            .or_else(|| normalize_kana_initial(&author));
        let haystack = format!("{}\n{author}", text(value, "title").unwrap_or_default()).to_lowercase();
        Some(Self { id, title, author, chars: number(value, "wordCount").unwrap_or(0.), haystack, initial })
    }
}

/// The filters of a list.
#[derive(Debug, Clone, Default)]
pub(super) struct Filter {
    /// What is searched for, as typed.
    pub search: String,
    pub romaji_only: bool,
    pub kana_row: Option<char>,
    pub kana_column: Option<char>,
}

impl Filter {
    pub(super) fn pack(&self, pack: &Pack) -> bool {
        let query = self.search.to_lowercase();
        (!self.romaji_only || pack.romaji())
            && (query.is_empty() || pack.shown_name().to_lowercase().contains(&query))
    }

    pub(super) fn work(&self, work: &Work) -> bool {
        let query = self.search.trim().to_lowercase();
        if !query.is_empty() && !work.haystack.contains(&query) {
            return false;
        }
        match (self.kana_column, self.kana_row) {
            (Some(column), _) => work.initial == Some(column),
            (None, Some(row)) => work.initial.and_then(kana_row_of) == Some(row),
            (None, None) => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(json: &str) -> Value {
        pipette_js_json::parse(json).expect("json")
    }

    #[test]
    fn a_text_without_spaces_counts_lines() {
        let text = |json| Text::from_value(&value(json)).expect("a text");
        assert_eq!(text(r#"{"id":"a","name":"A","wordCount":3,"lineCount":3}"#).size(), (false, 3.));
        assert_eq!(text(r#"{"id":"a","name":"A","wordCount":9,"lineCount":3}"#).size(), (true, 9.));
        assert_eq!(text(r#"{"id":"a","name":"A","wordCount":2}"#).size(), (true, 2.));
        assert_eq!(Text::from_value(&value(r#"{"id":"a","name":"A","deletedAt":"x"}"#)), None);
    }

    #[test]
    fn works_are_filtered_by_text_and_by_the_authors_kana() {
        let json = r#"{"name":"1","title":"Rashomon","author":"芥川","authorKana":"あくたがわ"}"#;
        let work = Work::from_value(&value(json)).expect("a work");
        let filter = |search: &str, row, column| Filter {
            search: search.into(),
            kana_row: row,
            kana_column: column,
            ..Filter::default()
        };
        assert!(filter(" rasho ", None, None).work(&work));
        assert!(!filter("x", None, None).work(&work));
        assert!(filter("", Some('ア'), None).work(&work));
        assert!(filter("", Some('ア'), Some('ア')).work(&work));
        assert!(!filter("", Some('ア'), Some('イ')).work(&work));
        assert!(!filter("", Some('カ'), None).work(&work));
    }
}
