// SPDX-License-Identifier: GPL-2.0-or-later
//! The state of one attempt and the steps that advance it on keystrokes,
//! backspace and word submits.

use std::collections::BTreeSet;

use pipette_js_json::{JsString, Object};

use crate::config::{Quote, TypingTestConfig};
use crate::entropy::Entropy;
use crate::js;
use crate::romaji::input::MatcherCache;
use crate::words::generator::EmptyWordList;
use crate::words::library::TextLibrary;
use crate::words::supply::{WordsForConfig, create_words_for_config, refill_time_mode_words};
use crate::words::weighting::WeakSpotBiasProfile;

crate::config::string_enum!(
    RunStatus {
        Countdown => "countdown",
        Waiting => "waiting",
        Running => "running",
        Finished => "finished",
        Paused => "paused",
    }
);

/// One moment on the two clocks. Everything elapsed is measured on the
/// monotonic one, so that setting the wall clock does not touch a run; the
/// wall clock only gives dates. The times of a run's state are monotonic.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Now {
    /// Milliseconds on a clock that never goes back. It should count the time
    /// the computer sleeps, or a sleeping run goes on where it was.
    pub monotonic_ms: f64,
    /// `Date.now()`: milliseconds since the epoch.
    pub wall_ms: f64,
}

impl Now {
    /// What to add to a monotonic time for the wall time.
    pub fn wall_offset_ms(self) -> f64 {
        self.wall_ms - self.monotonic_ms
    }
}

/// What the steps of a run need from outside: the time, the loaded word
/// sources and the random draws.
pub struct RunContext<'a> {
    pub now: Now,
    pub library: &'a TextLibrary,
    pub entropy: &'a mut dyn Entropy,
}

impl<'a> RunContext<'a> {
    pub fn new(now: Now, library: &'a TextLibrary, entropy: &'a mut dyn Entropy) -> Self {
        Self { now, library, entropy }
    }
}

/// A running run is updated every second; a gap this long between two updates
/// is not typing: the computer slept, or the timers of a window in the
/// background were slowed.
pub const RUN_GAP_MS: f64 = 5000.0;
const RUN_UPDATE_MS: f64 = 1000.0;

/// Whether a key submits a word: a half-width or full-width space.
pub fn is_submit_key(key: &str) -> bool {
    key == " " || key == "\u{3000}"
}

#[derive(Debug, Clone, PartialEq)]
pub struct WordResult {
    pub word: JsString,
    pub typed: JsString,
    pub correct: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypingTestState {
    pub status: RunStatus,
    /// New for every start, kept across pause and resume.
    pub run_id: String,
    pub words: Vec<JsString>,
    pub current_word_index: usize,
    pub current_input: JsString,
    pub composition_text: JsString,
    pub word_results: Vec<WordResult>,
    /// When the run started and ended, on the monotonic clock.
    pub start_time: Option<f64>,
    pub end_time: Option<f64>,
    /// The wall time of `start_time`, for comparing with the dates of saved
    /// results.
    pub started_at_ms: Option<f64>,
    /// When the run was last updated, on the monotonic and the wall clock.
    pub seen_at_ms: Option<f64>,
    pub seen_wall_ms: Option<f64>,
    /// A gap came into the run ([`Self::take_out_gap`]), so the times of its
    /// keystroke log no longer match it.
    pub gapped: bool,
    pub correct_chars: f64,
    pub incorrect_chars: f64,
    /// Every key the test saw, rejected ones included: KSPC's numerator.
    pub total_keystrokes: f64,
    /// The characters confirmed: KSPC's denominator.
    pub confirmed_chars: f64,
    /// An IME composition made `total_keystrokes` too low to use.
    pub kspc_uncomputable: bool,
    pub current_quote: Option<Quote>,
    pub wpm_history: Vec<f64>,
    /// The words that end a line.
    pub line_breaks: BTreeSet<usize>,
    pub line_indents: Vec<JsString>,
    /// Romaji input: the accepted keys of the current word.
    pub romaji_keystrokes: JsString,
    /// Kana input: the finished kana of the current word.
    pub kana_char_index: usize,
    /// Kana input: the first stroke of a 濁音 or 半濁音 has landed.
    pub kana_awaiting_mark: bool,
    pub kana_segment_erred: bool,
    /// Whether the loaded imported text is kana only.
    pub romaji_capable: bool,
    /// Mistakes per target character (romaji: per canonical spelling), a
    /// number each.
    pub mistakes: Object,
    pub romaji_segment_erred: bool,
    /// A wrong key was typed while the current word's final ん waited and the
    /// next word's first kana was expected. It becomes
    /// `romaji_segment_erred` when the word advances.
    pub romaji_next_segment_erred: bool,
    /// Positions of the current word already counted by a Backspace.
    pub missed_positions: Vec<usize>,
    /// The weak tokens this run samples toward, fixed when it starts.
    pub weak_spot_profile: Option<WeakSpotBiasProfile>,
    /// The last word sampled before decoration, the seed of the next refill.
    pub last_raw_word: Option<JsString>,
    pub(crate) matcher: MatcherCache,
}

impl TypingTestState {
    /// A new run of `words`, `freshState` with a new run id.
    pub fn fresh(
        words: WordsForConfig,
        status: RunStatus,
        weak_spot_profile: Option<WeakSpotBiasProfile>,
        run_id: String,
    ) -> Self {
        Self {
            status,
            run_id,
            words: words.words,
            current_word_index: 0,
            current_input: "".into(),
            composition_text: "".into(),
            word_results: Vec::new(),
            start_time: None,
            end_time: None,
            started_at_ms: None,
            seen_at_ms: None,
            seen_wall_ms: None,
            gapped: false,
            correct_chars: 0.0,
            incorrect_chars: 0.0,
            total_keystrokes: 0.0,
            confirmed_chars: 0.0,
            kspc_uncomputable: false,
            current_quote: words.quote,
            wpm_history: Vec::new(),
            line_breaks: words.line_breaks.into_iter().collect(),
            line_indents: words.line_indents,
            romaji_keystrokes: "".into(),
            kana_char_index: 0,
            kana_awaiting_mark: false,
            kana_segment_erred: false,
            romaji_capable: words.romaji_capable,
            mistakes: Object::new(),
            romaji_segment_erred: false,
            romaji_next_segment_erred: false,
            missed_positions: Vec::new(),
            weak_spot_profile,
            last_raw_word: words.last_raw_word,
            matcher: MatcherCache::default(),
        }
    }

    /// Samples the words of a new run and starts it.
    pub fn create(
        config: &TypingTestConfig,
        language: &str,
        status: RunStatus,
        weak_spot_profile: Option<WeakSpotBiasProfile>,
        ctx: &mut RunContext<'_>,
    ) -> Result<Self, EmptyWordList> {
        let words =
            create_words_for_config(config, language, weak_spot_profile.as_ref(), ctx.library, ctx.entropy)?;
        let run_id = ctx.entropy.run_id();
        Ok(Self::fresh(words, status, weak_spot_profile, run_id))
    }

    /// Sets the clock of a run that has `elapsed_ms` of it behind it.
    pub fn start_clock(&mut self, now: Now, elapsed_ms: f64) {
        self.start_time = Some(now.monotonic_ms - elapsed_ms);
        self.started_at_ms = Some(now.wall_ms - elapsed_ms);
        self.seen_at_ms = Some(now.monotonic_ms);
        self.seen_wall_ms = Some(now.wall_ms);
    }

    /// The run updated at `now`. In a run without a time limit, a gap since
    /// the last update is left out of its time, as a pause is, but for the one
    /// update that was due. A run with a time limit ends at its limit instead.
    /// The keystroke log, timed on the wall clock, no longer matches the run
    /// then, nor once that clock is set.
    pub fn take_out_gap(&mut self, config: &TypingTestConfig, now: Now) {
        let (RunStatus::Running, Some(start)) = (self.status, self.start_time) else { return };
        let gap = now.monotonic_ms - self.seen_at_ms.unwrap_or(now.monotonic_ms);
        let wall_gap = now.wall_ms - self.seen_wall_ms.unwrap_or(now.wall_ms);
        let removed = if gap >= RUN_GAP_MS && !config.is_time_bounded() { gap - RUN_UPDATE_MS } else { 0.0 };
        self.start_time = Some(start + removed);
        self.seen_at_ms = Some(now.monotonic_ms);
        self.seen_wall_ms = Some(now.wall_ms);
        if removed > 0.0 || (wall_gap - gap).abs() >= RUN_GAP_MS {
            self.gapped = true;
        }
    }

    /// The word being typed.
    pub fn current_word(&self) -> Option<&JsString> {
        self.words.get(self.current_word_index)
    }

    /// Adds a character to the current input.
    pub fn handle_char(&mut self, c: &JsString) {
        if self.current_word_index >= self.words.len() {
            return;
        }
        self.current_input = js::concat(&self.current_input, c);
    }

    /// Finishes the run when the last word is fully typed. Returns whether
    /// it did.
    pub fn try_finish_last_word(&mut self, now_ms: f64) -> bool {
        if self.current_word_index + 1 != self.words.len() {
            return false;
        }
        let Some(word) = self.current_word() else { return false };
        if self.current_input != *word {
            return false;
        }
        let word = word.clone();
        // No separator follows the last word.
        let correct = js::len(&word) as f64;
        self.current_word_index += 1;
        self.current_input = "".into();
        self.word_results.push(WordResult { word: word.clone(), typed: word, correct: true });
        self.correct_chars += correct;
        self.confirmed_chars += correct;
        self.status = RunStatus::Finished;
        self.end_time = Some(now_ms);
        self.missed_positions.clear();
        self.romaji_segment_erred = false;
        true
    }

    /// After a word moved into the results: refills a time-bounded run, or
    /// finishes the run past its last word.
    pub fn advance_after_word(
        &mut self,
        config: &TypingTestConfig,
        language: &str,
        ctx: &mut RunContext<'_>,
    ) {
        let next = self.current_word_index;
        if config.is_time_bounded() {
            let Some(refill) = refill_time_mode_words(
                self.words.len(),
                next,
                config,
                language,
                self.weak_spot_profile.as_ref(),
                self.last_raw_word.as_ref(),
                ctx.library,
                ctx.entropy,
            ) else {
                return;
            };
            self.words.extend(refill.words);
            self.line_breaks.extend(refill.line_breaks);
            if let Some(last) = refill.last_raw_word {
                self.last_raw_word = Some(last);
            }
            return;
        }
        if next >= self.words.len() {
            self.status = RunStatus::Finished;
            self.end_time = Some(ctx.now.monotonic_ms);
        }
    }

    /// Submits the current word (Space, or Enter at a line end).
    pub fn handle_space(&mut self, config: &TypingTestConfig, language: &str, ctx: &mut RunContext<'_>) {
        let Some(word) = self.current_word().cloned() else { return };
        let typed = std::mem::replace(&mut self.current_input, "".into());
        let counts = compute_word_char_counts(&word, &typed);
        self.apply_word_mistakes(&word, &typed);
        self.current_word_index += 1;
        self.word_results.push(WordResult { correct: typed == word, word, typed });
        self.correct_chars += counts.correct;
        self.incorrect_chars += counts.incorrect;
        self.confirmed_chars += counts.correct + counts.incorrect;
        self.missed_positions.clear();
        self.romaji_segment_erred = false;
        self.advance_after_word(config, language, ctx);
    }

    /// Counts a mistake for each position of the word that was typed wrong
    /// or not typed, and not counted by a Backspace. Positions are code
    /// points, as [`Self::handle_backspace`] counts them.
    fn apply_word_mistakes(&mut self, word: &JsString, typed: &JsString) {
        let typed = js::code_points(typed);
        for (i, key) in js::code_points(word).into_iter().enumerate() {
            if typed.get(i) == Some(&key) || self.missed_positions.contains(&i) {
                continue;
            }
            js::add_to(&mut self.mistakes, &key, 1.0);
        }
    }

    /// Deletes the last code point, counting it once when it was wrong.
    pub fn handle_backspace(&mut self) {
        let mut input = js::code_points(&self.current_input);
        let Some(last) = input.pop() else { return };
        let position = input.len();
        let target = self.current_word().and_then(|word| js::code_points(word).into_iter().nth(position));
        if let Some(target) = target
            && target != last
            && !self.missed_positions.contains(&position)
        {
            js::add_to(&mut self.mistakes, &target, 1.0);
            self.missed_positions.push(position);
        }
        self.current_input = input.iter().fold("".into(), |all, point| js::concat(&all, point));
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WordCharCounts {
    pub correct: f64,
    pub incorrect: f64,
}

/// The correct and incorrect characters of a submitted word, the separator
/// after it counted as correct.
pub fn compute_word_char_counts(word: &JsString, typed: &JsString) -> WordCharCounts {
    let word = word.utf16_units();
    let typed = typed.utf16_units();
    let matching = word.iter().zip(&typed).filter(|(a, b)| a == b).count();
    WordCharCounts {
        correct: 1.0 + matching as f64,
        incorrect: (word.len().max(typed.len()) - matching) as f64,
    }
}
