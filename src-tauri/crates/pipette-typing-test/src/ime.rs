// SPDX-License-Identifier: GPL-2.0-or-later
//! Input that does not come as key presses: an input method's composition,
//! and text put into the test's input field.

use pipette_js_json::JsString;
use unicode_normalization::UnicodeNormalization;

/// The least time between two spaces an input method inserted.
const IME_SPACE_DEBOUNCE_MS: f64 = 50.0;

/// What an insertion outside a composition does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InsertedInput {
    /// A space the input method swallowed as a key: press Space.
    Space,
    /// Committed text, NFC normalized (a compose sequence can commit a
    /// letter and a combining mark): insert it.
    Text(String),
}

/// The input field of the test view.
#[derive(Debug, Clone, Default)]
pub struct ImeState {
    composing: bool,
    last_space_ms: f64,
    /// A composition started while a romaji or kana guide was shown, so the
    /// OS input method is on and keys do not reach the test.
    detected: bool,
    run_id: String,
}

impl ImeState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_composing(&self) -> bool {
        self.composing
    }

    /// Whether to show the "turn the input method off" hint. It stays for
    /// the run.
    pub fn ime_detected(&self) -> bool {
        self.detected
    }

    /// Forgets the hint when the run is another one.
    pub fn sync_run(&mut self, run_id: &str) {
        if self.run_id != run_id {
            self.run_id = run_id.to_owned();
            self.detected = false;
        }
    }

    pub fn composition_started(&mut self, guide_shown: bool) {
        self.composing = true;
        if guide_shown {
            self.detected = true;
        }
    }

    pub fn composition_ended(&mut self) {
        self.composing = false;
    }

    /// An insertion into the field that is not part of a composition.
    /// `text` is the inserted text; paste, drop and replacement are not
    /// insertions. `allow_text` is false where typed text only arrives as
    /// keys, and while a dialog is open.
    pub fn inserted(&mut self, text: &str, allow_text: bool, now_ms: f64) -> Option<InsertedInput> {
        if self.composing {
            return None;
        }
        if text == " " || text == "\u{3000}" {
            if now_ms - self.last_space_ms <= IME_SPACE_DEBOUNCE_MS {
                return None;
            }
            self.last_space_ms = now_ms;
            return Some(InsertedInput::Space);
        }
        if !allow_text || text.is_empty() {
            return None;
        }
        Some(InsertedInput::Text(text.nfc().collect()))
    }
}

/// The text of an `insertText` input event, or `None` for another input.
pub fn to_inserted_text(input_type: &str, data: Option<&str>) -> Option<JsString> {
    let data = data.filter(|d| !d.is_empty())?;
    (input_type == "insertText").then(|| data.nfc().collect::<String>().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_space_is_taken_once_within_the_debounce() {
        let mut ime = ImeState::new();
        assert_eq!(ime.inserted(" ", false, 1000.0), Some(InsertedInput::Space));
        assert_eq!(ime.inserted("\u{3000}", false, 1050.0), None);
        assert_eq!(ime.inserted("\u{3000}", false, 1051.0), Some(InsertedInput::Space));
    }

    #[test]
    fn text_is_normalized_and_only_taken_where_allowed() {
        let mut ime = ImeState::new();
        let text = Some(InsertedInput::Text("\u{e9}".to_owned()));
        assert_eq!(ime.inserted("e\u{301}", true, 0.0), text);
        assert_eq!(ime.inserted("a", false, 0.0), None);
        ime.composition_started(false);
        assert_eq!(ime.inserted("a", true, 0.0), None);
        assert_eq!(ime.inserted(" ", true, 1000.0), None);
        ime.composition_ended();
        assert!(ime.inserted("a", true, 0.0).is_some());
    }

    #[test]
    fn the_hint_stays_until_another_run() {
        let mut ime = ImeState::new();
        ime.sync_run("one");
        ime.composition_started(false);
        assert!(!ime.ime_detected());
        ime.composition_started(true);
        ime.composition_ended();
        ime.sync_run("one");
        assert!(ime.ime_detected());
        ime.sync_run("two");
        assert!(!ime.ime_detected());
    }
}
