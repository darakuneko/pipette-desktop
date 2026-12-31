// SPDX-License-Identifier: GPL-2.0-or-later
//! What an input method does, as the events of the test: the text it composes
//! and commits, as the shipped app's hidden text field reports them.

use pipette_js_json::JsString;
use pipette_typing_test::host::Event;
use pipette_typing_test::ime::{ImeState, InsertedInput};
use pipette_typing_test::key::KeyEvent;

/// The composition of the test's input field.
#[derive(Debug, Default)]
pub struct Composition {
    ime: ImeState,
    /// The text being composed, which the input method asks back.
    marked: String,
    run_id: String,
}

impl Composition {
    pub fn is_composing(&self) -> bool {
        self.ime.is_composing()
    }

    pub fn marked(&self) -> &str {
        &self.marked
    }

    /// Whether to ask the user to turn the input method off.
    pub fn ime_detected(&self) -> bool {
        self.ime.ime_detected()
    }

    /// Forgets the hint of another run; says whether the run is another one.
    pub fn sync_run(&mut self, run_id: &str) -> bool {
        self.ime.sync_run(run_id);
        let another = self.run_id != run_id;
        if another {
            run_id.clone_into(&mut self.run_id);
        }
        another
    }

    /// The input method shows `text` as composed; `guide_shown` says romaji
    /// or kana input judges the keys, which a composition keeps from them.
    pub fn preedit(&mut self, text: &str, guide_shown: bool) -> Vec<Event<'static>> {
        let mut events = Vec::new();
        if !self.ime.is_composing() {
            if text.is_empty() {
                return events;
            }
            self.ime.composition_started(guide_shown);
            events.push(Event::CompositionStart);
        }
        self.marked = text.to_owned();
        events.push(Event::CompositionUpdate(JsString::from(text)));
        events
    }

    /// The input method, or the system, puts `text` into the field: the end
    /// of a composition, or else text put in without one. `text_allowed` is
    /// false where typed text only arrives as keys, and while a dialog is
    /// open.
    pub fn commit(&mut self, text: &str, text_allowed: bool, now_ms: f64) -> Vec<Event<'static>> {
        if self.ime.is_composing() {
            return self.end(text);
        }
        match self.ime.inserted(text, text_allowed, now_ms) {
            // A space the input method kept from being a key.
            Some(InsertedInput::Space) => vec![Event::Key(KeyEvent::new(" "))],
            Some(InsertedInput::Text(text)) => vec![Event::InsertedText(JsString::from(text.as_str()))],
            None => Vec::new(),
        }
    }

    /// Ends a composition with `text`, an empty one when it is dropped: a key
    /// went past the input method, the focus left, or it was cancelled.
    pub fn end(&mut self, text: &str) -> Vec<Event<'static>> {
        if !self.ime.is_composing() {
            return Vec::new();
        }
        self.ime.composition_ended();
        self.marked.clear();
        vec![Event::CompositionEnd(JsString::from(text))]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(events: &[Event<'_>]) -> Vec<String> {
        events
            .iter()
            .map(|event| match event {
                Event::CompositionStart => "start".to_owned(),
                Event::CompositionUpdate(text) => format!("update {}", text.to_string_lossy()),
                Event::CompositionEnd(text) => format!("end {}", text.to_string_lossy()),
                Event::InsertedText(text) => format!("insert {}", text.to_string_lossy()),
                Event::Key(key) => format!("key {}", key.key),
                _ => "other".to_owned(),
            })
            .collect()
    }

    #[test]
    fn a_composition_is_reported_from_its_start_to_its_end() {
        let mut composition = Composition::default();
        composition.sync_run("one");
        assert_eq!(names(&composition.preedit("k", true)), ["start", "update k"]);
        assert_eq!(names(&composition.preedit("か", true)), ["update か"]);
        assert_eq!(composition.marked(), "か");
        assert!(composition.ime_detected());
        assert_eq!(names(&composition.commit("蚊", true, 0.0)), ["end 蚊"]);
        assert_eq!(composition.marked(), "");
        // An empty preedit does not start one.
        assert!(composition.preedit("", true).is_empty());
    }

    #[test]
    fn a_cleared_preedit_waits_for_its_commit() {
        let mut composition = Composition::default();
        composition.preedit("ni", false);
        assert_eq!(names(&composition.preedit("", false)), ["update "]);
        assert_eq!(names(&composition.commit("に", false, 0.0)), ["end に"]);
        assert!(!composition.ime_detected());
    }

    #[test]
    fn a_dropped_composition_ends_with_nothing() {
        let mut composition = Composition::default();
        assert!(composition.end("").is_empty());
        composition.preedit("´", false);
        assert_eq!(names(&composition.end("")), ["end "]);
    }

    #[test]
    fn text_without_a_composition_is_a_space_or_an_insertion() {
        let mut composition = Composition::default();
        assert_eq!(names(&composition.commit("\u{3000}", false, 1000.0)), ["key  "]);
        assert!(composition.commit(" ", false, 1040.0).is_empty());
        assert_eq!(names(&composition.commit("e\u{301}", true, 2000.0)), ["insert é"]);
        assert!(composition.commit("a", false, 3000.0).is_empty());
    }
}
