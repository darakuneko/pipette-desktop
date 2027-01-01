// SPDX-License-Identifier: GPL-2.0-or-later
//! A host playing an imported text on a keyboard that has the letters, typed
//! as a person would: the key event, then the poll that sees the press.

// Each test binary uses its own part of these.
#![allow(dead_code)]

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use pipette_js_json::{Object, Value};
use pipette_keycodes::KeycodeTable;
use pipette_typing_test::config::{Mode, TypingTestConfig};
use pipette_typing_test::entropy::Entropy;
use pipette_typing_test::host::{
    AnalyticsKeyboard, Event, HostOptions, HostSetup, MatrixPoll, Outcome, TypingTestHost,
};
use pipette_typing_test::key::KeyEvent;
use pipette_typing_test::results::TypingTestResult;
use pipette_typing_test::run_log::{RunKeystroke, RunKeystrokeLog};
use pipette_typing_test::run_state::{Now, RunStatus};
use pipette_typing_test::typing_test::Load;
use pipette_typing_test::words::library::TextLibrary;

/// Draws that differ, from a fixed seed, and ids that count.
#[derive(Default)]
pub struct Dice {
    state: u64,
    runs: u32,
}

impl Entropy for Dice {
    fn random(&mut self) -> f64 {
        self.state = self.state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (self.state >> 11) as f64 / (1u64 << 53) as f64
    }

    fn run_id(&mut self) -> String {
        self.runs += 1;
        format!("run-{}", self.runs)
    }
}

/// What the wall clock is ahead of the monotonic one as a rig starts.
pub const WALL_OFFSET_MS: f64 = 1_750_000_000_000.0;

/// The record of a text of the store.
pub fn text_record(text: &str, romaji_capable: bool) -> Value {
    let object = |entries: [(&str, Value); 2]| Value::Object(entries.into_iter().collect::<Object>());
    let meta = [("romajiCapable", Value::Bool(romaji_capable)), ("name", Value::from("T"))];
    let data = [("name", Value::from("T")), ("text", Value::from(text))];
    object([("meta", object(meta)), ("data", object(data))])
}

/// Words of a few letters, `count` of them.
pub fn words(count: usize) -> String {
    let list = ["quick", "brown", "fox", "jumps", "over"];
    (0..count).map(|i| list[i % list.len()]).collect::<Vec<_>>().join(" ")
}

/// Everything the outcomes asked for.
#[derive(Default)]
pub struct Done {
    pub events: Vec<Value>,
    pub results: Vec<TypingTestResult>,
    pub renames: Vec<(String, String)>,
    pub logs: Vec<(String, RunKeystrokeLog)>,
}

pub struct Rig {
    pub host: TypingTestHost,
    pub now: f64,
    pub wall_offset: f64,
    pub done: Done,
    pub keycodes: Arc<KeycodeTable>,
    keymap: HashMap<(u32, u32, u32), u16>,
    positions: HashMap<char, (u32, u32)>,
}

const KEYS: &str = "abcdefghijklmnopqrstuvwxyz ";

pub fn keyboard(uid: &str) -> AnalyticsKeyboard {
    AnalyticsKeyboard { uid: uid.to_owned(), vendor_id: 1, product_id: 2, product_name: "K".to_owned() }
}

pub fn options() -> HostOptions {
    HostOptions { consent_accepted: true, ..HostOptions::default() }
}

impl Rig {
    pub fn new(config: TypingTestConfig, library: TextLibrary, history: Vec<TypingTestResult>) -> Self {
        let keycodes = Arc::new(KeycodeTable::new(6));
        let mut keymap = HashMap::new();
        let mut positions = HashMap::new();
        for (i, c) in KEYS.chars().chain(['\n', '\u{8}']).enumerate() {
            let name = match c {
                ' ' => "KC_SPACE".to_owned(),
                '\n' => "KC_ENTER".to_owned(),
                '\u{8}' => "KC_BSPACE".to_owned(),
                c => format!("KC_{}", c.to_ascii_uppercase()),
            };
            let position = (i as u32 / 10, i as u32 % 10);
            let code = u16::try_from(keycodes.deserialize(&name)).expect("keycode");
            keymap.insert((0, position.0, position.1), code);
            positions.insert(c, position);
        }
        let now = 1000.0;
        let setup = HostSetup {
            config,
            language: "english".to_owned(),
            library,
            entropy: Box::new(Dice::default()),
            history: Some(history),
            run_logs: HashMap::new(),
        };
        let host = TypingTestHost::new(setup, Now { monotonic_ms: now, wall_ms: now + WALL_OFFSET_MS });
        let mut rig = Self {
            host,
            now,
            wall_offset: WALL_OFFSET_MS,
            done: Done::default(),
            keycodes: keycodes.clone(),
            keymap,
            positions,
        };
        rig.send(Event::Options(options()));
        rig.send(Event::Keyboard(Some((keyboard("kb"), keycodes))));
        rig
    }

    /// An imported text's run, started as the user starts one.
    pub fn text(text: &str) -> Self {
        Self::text_with(text, false, TypingTestConfig::new(Mode::FileImport { text_id: "t".into() }))
    }

    pub fn text_with(text: &str, romaji_capable: bool, config: TypingTestConfig) -> Self {
        let mut library = TextLibrary::new();
        assert!(library.insert_file_import(library.read_ticket(), "t", &text_record(text, romaji_capable)));
        let mut rig = Self::new(config, library, Vec::new());
        rig.send(Event::Restart { countdown: false });
        rig
    }

    pub fn clocks(&self) -> Now {
        Now { monotonic_ms: self.now, wall_ms: self.now + self.wall_offset }
    }

    pub fn send(&mut self, event: Event<'_>) -> Load {
        let outcome = self.host.handle(event, self.clocks());
        self.keep(outcome)
    }

    pub fn keep(&mut self, outcome: Outcome) -> Load {
        self.done.events.extend(outcome.events);
        self.done.results.extend(outcome.save_result);
        self.done.renames.extend(outcome.rename);
        self.done.logs.extend(outcome.save_log);
        outcome.load
    }

    pub fn advance(&mut self, ms: f64) {
        self.now += ms;
    }

    pub fn key(&mut self, c: char) {
        self.key_as(c, false);
    }

    pub fn key_as(&mut self, c: char, repeat: bool) {
        let key = match c {
            '\n' => "Enter".to_owned(),
            '\u{8}' => "Backspace".to_owned(),
            c => c.to_string(),
        };
        self.send(Event::Key(KeyEvent { repeat, ..KeyEvent::new(key) }));
    }

    /// A poll that sees these keys down.
    pub fn frame(&mut self, down: &[char]) {
        let pressed: BTreeSet<(u32, u32)> =
            down.iter().filter_map(|c| self.positions.get(c).copied()).collect();
        let (keymap, keycodes) = (self.keymap.clone(), self.keycodes.clone());
        self.send(Event::Matrix(MatrixPoll {
            pressed: &pressed,
            keymap: &keymap,
            keycodes: &keycodes,
            tapping_term_ms: None,
            ambient: false,
        }));
    }

    /// One keystroke, 100 ms long.
    pub fn stroke(&mut self, c: char) {
        self.key(c);
        self.advance(10.0);
        self.frame(&[c]);
        self.advance(40.0);
        self.frame(&[]);
        self.advance(50.0);
    }

    /// The character the run asks for next.
    pub fn next(&self) -> char {
        let state = self.host.state();
        let word = state.current_word().and_then(|w| w.as_str().map(str::to_owned)).unwrap_or_default();
        let typed = state.current_input.as_str().map_or(0, |s| s.chars().count());
        word.chars()
            .nth(typed)
            .unwrap_or_else(|| if state.line_breaks.contains(&state.current_word_index) { '\n' } else { ' ' })
    }

    pub fn type_correctly(&mut self, keys: usize) {
        for _ in 0..keys {
            self.stroke(self.next());
        }
    }

    pub fn finish(&mut self) {
        while self.host.state().status != RunStatus::Finished {
            self.stroke(self.next());
        }
    }

    /// The keystrokes of the last saved log, with their words' indexes.
    pub fn logged(&self) -> Vec<(usize, RunKeystroke)> {
        let (_, log) = self.done.logs.last().expect("a saved log");
        log.words.iter().flat_map(|w| w.keystrokes.iter().map(|k| (w.index, k.clone()))).collect()
    }

    /// The logged keystrokes whose typed character is not on the key
    /// pressed.
    pub fn joined_to_another_key(&self) -> usize {
        let on_key = |k: &RunKeystroke| {
            let wrong = k.correct == Some(false);
            let typed = if wrong { &k.typed_char } else { &k.expected_char };
            let typed = typed.as_ref()?.as_str()?.chars().next()?;
            // Backspace types nothing: it is judged by its own key.
            let position = *self.positions.get(&typed)?;
            let pressed = (k.row as u32, k.col as u32);
            (pressed != self.positions[&'\u{8}']).then_some(position == pressed)
        };
        self.logged().iter().filter(|(_, k)| on_key(k) == Some(false)).count()
    }

    /// The logged keystrokes that expected a character and were not judged
    /// right.
    pub fn not_right(&self) -> usize {
        let judged = |k: &RunKeystroke| k.expected_char.is_some() && k.correct != Some(true);
        self.logged().iter().filter(|(_, k)| judged(k)).count()
    }

    /// Makes the key that types `c` hold another keycode.
    pub fn set_keycode(&mut self, c: char, name: &str) {
        let (row, col) = self.positions[&c];
        let code = u16::try_from(self.keycodes.deserialize(name)).expect("keycode");
        self.keymap.insert((0, row, col), code);
    }
}
