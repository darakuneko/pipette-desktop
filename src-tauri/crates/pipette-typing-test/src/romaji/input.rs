// SPDX-License-Identifier: GPL-2.0-or-later
//! Romaji input: when it judges the keys of a run, and what each key does.

use std::borrow::Cow;
use std::sync::Arc;

use pipette_js_json::JsString;

use crate::config::string_enum;
use crate::config::{
    InputMethod, Mode, ROMAJI_INPUT_LANGUAGES, RomajiCaseStyle, RomajiDetailSettings, TypingTestConfig,
};
use crate::js;
use crate::romaji::engine::{RomajiAccept, RomajiMatcher, canonical_romaji};
use crate::run_state::{RunContext, RunStatus, TypingTestState, WordResult, is_submit_key};
use crate::words::generator::capitalize;

string_enum!(
    /// How a kana capable config is typed.
    JapaneseInputMethod {
        Direct => "direct",
        Romaji => "romaji",
        Kana => "kana",
    }
);

/// Whether the keystroke engines can judge this mode and content at all.
/// `text_romaji_capable` only counts for an imported text.
pub fn is_romaji_capable(
    config: &TypingTestConfig,
    language: &str,
    text_romaji_capable: Option<bool>,
) -> bool {
    match &config.mode {
        Mode::Words { .. } | Mode::Time { .. } => ROMAJI_INPUT_LANGUAGES.contains(&language),
        Mode::Tatoeba { language, .. } => ROMAJI_INPUT_LANGUAGES.contains(&language.as_str()),
        Mode::FileImport { .. } => text_romaji_capable == Some(true),
        Mode::Quote { .. } => false,
    }
}

/// Whether the config has keystroke judging on; it is on until it is set to
/// false.
pub fn is_romaji_input_enabled(config: &TypingTestConfig) -> bool {
    !matches!(config.mode, Mode::Quote { .. }) && config.romaji_input != Some(false)
}

/// The Romaji Settings of a config.
pub fn romaji_detail(config: &TypingTestConfig) -> Option<&RomajiDetailSettings> {
    match config.mode {
        Mode::Quote { .. } => None,
        _ => config.romaji.as_ref(),
    }
}

pub fn is_kana_input_selected(config: &TypingTestConfig) -> bool {
    romaji_detail(config).and_then(|d| d.input_method) == Some(InputMethod::Kana)
}

pub fn resolve_japanese_input_method(config: &TypingTestConfig) -> JapaneseInputMethod {
    if !is_romaji_input_enabled(config) {
        JapaneseInputMethod::Direct
    } else if is_kana_input_selected(config) {
        JapaneseInputMethod::Kana
    } else {
        JapaneseInputMethod::Romaji
    }
}

pub fn is_romaji_input_active(
    config: &TypingTestConfig,
    language: &str,
    text_romaji_capable: Option<bool>,
) -> bool {
    is_romaji_input_enabled(config)
        && is_romaji_capable(config, language, text_romaji_capable)
        && !is_kana_input_selected(config)
}

/// Copies the romaji choices of `from` into a config built from scratch.
pub fn carry_romaji_fields(from: &TypingTestConfig, into: &mut TypingTestConfig) {
    if matches!(from.mode, Mode::Quote { .. }) {
        return;
    }
    if from.romaji_input.is_some() {
        into.romaji_input = from.romaji_input;
    }
    if from.romaji.is_some() {
        into.romaji = from.romaji.clone();
    }
}

#[derive(Debug, Clone)]
struct Cached {
    word: JsString,
    keystrokes: JsString,
    detail: Option<RomajiDetailSettings>,
    matcher: RomajiMatcher,
}

impl Cached {
    fn is_for(&self, word: &JsString, keystrokes: &JsString, detail: Option<&RomajiDetailSettings>) -> bool {
        self.word == *word && self.keystrokes == *keystrokes && self.detail.as_ref() == detail
    }
}

/// The matcher of the current word as last used, so that a key does not
/// replay the whole word. It is derived from the state: two states are equal
/// whatever it holds.
#[derive(Debug, Clone, Default)]
pub(crate) struct MatcherCache(Option<Box<Cached>>);

impl PartialEq for MatcherCache {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl MatcherCache {
    /// The matcher after `keystrokes`, taken out when it is the one held.
    fn take(
        &mut self,
        word: &JsString,
        keystrokes: &JsString,
        detail: Option<&RomajiDetailSettings>,
    ) -> RomajiMatcher {
        match self.0.take() {
            Some(cached) if cached.is_for(word, keystrokes, detail) => cached.matcher,
            _ => build_romaji_matcher(word, keystrokes, detail),
        }
    }

    fn keep(
        &mut self,
        word: JsString,
        keystrokes: JsString,
        detail: Option<&RomajiDetailSettings>,
        matcher: RomajiMatcher,
    ) {
        self.0 = Some(Box::new(Cached { word, keystrokes, detail: detail.cloned(), matcher }));
    }
}

/// The matcher of the current word of `state`.
pub(crate) fn current_matcher<'a>(
    state: &'a TypingTestState,
    word: &JsString,
    detail: Option<&RomajiDetailSettings>,
) -> Cow<'a, RomajiMatcher> {
    match &state.matcher.0 {
        Some(cached) if cached.is_for(word, &state.romaji_keystrokes, detail) => {
            Cow::Borrowed(&cached.matcher)
        }
        _ => Cow::Owned(build_romaji_matcher(word, &state.romaji_keystrokes, detail)),
    }
}

/// Holds the matcher of the current word, for the guide to be asked often.
pub(crate) fn hold_current_matcher(state: &mut TypingTestState, config: &TypingTestConfig) {
    let Some(word) = state.current_word().cloned() else { return };
    let detail = romaji_detail(config);
    let matcher = state.matcher.take(&word, &state.romaji_keystrokes, detail);
    state.matcher.keep(word, state.romaji_keystrokes.clone(), detail, matcher);
}

/// Keystrokes that never confirm a waiting ん by starting the next word:
/// after a single "n", a vowel or "y" reads as な or にゃ row kana, and "n"
/// is ん's own second keystroke.
fn never_confirms_n(c: &str) -> bool {
    c.starts_with(['a', 'i', 'u', 'e', 'o', 'n', 'y'])
}

/// Whether the word at `index` ends a line and only Enter may commit it.
fn holds_for_enter(state: &TypingTestState, index: usize, config: &TypingTestConfig) -> bool {
    state.line_breaks.contains(&index) && is_line_end_enter_required(config)
}

/// Whether `c` confirms the current word's waiting final ん as the next
/// word's first keystroke. A keystroke the current word accepts ("n", "n'")
/// is always ん's own. `matcher` is the current word's.
fn confirms_pending_n(
    state: &TypingTestState,
    matcher: &RomajiMatcher,
    c: &str,
    config: &TypingTestConfig,
) -> bool {
    let Some(next) = state.words.get(state.current_word_index + 1) else { return false };
    matcher.is_pending_final_n()
        && !never_confirms_n(c)
        && !holds_for_enter(state, state.current_word_index, config)
        && matcher.clone().accept(c) == RomajiAccept::Reject
        && RomajiMatcher::new(next, romaji_detail(config)).accept(c) != RomajiAccept::Reject
}

/// Whether the key just taken finishes the word. A word-final ん typed with
/// one "n" waits, as a second "n" may follow: [`confirms_pending_n`] takes
/// it with the next word's first key. After the last word of a run, which
/// nothing follows, the single "n" finishes it at once.
fn finishes_word(
    accepted: RomajiAccept,
    matcher: &RomajiMatcher,
    state: &TypingTestState,
    config: &TypingTestConfig,
) -> bool {
    if !matcher.is_complete() || holds_for_enter(state, state.current_word_index, config) {
        return false;
    }
    accepted == RomajiAccept::Complete
        || matcher.is_pending_final_n()
            && !config.is_time_bounded()
            && state.current_word_index + 1 >= state.words.len()
}

/// Whether the guide must spell the final ん of the word at `index` by two
/// keys: the next word starts with a key that cannot confirm a single "n".
pub(crate) fn guide_doubles_final_n(
    state: &TypingTestState,
    index: usize,
    config: &TypingTestConfig,
) -> bool {
    let Some(next) = state.words.get(index + 1) else { return false };
    !holds_for_enter(state, index, config)
        && RomajiMatcher::new(next, romaji_detail(config))
            .next_guide_char(false)
            .is_some_and(|head| never_confirms_n(&head.to_string_lossy()))
}

/// Whether what is expected now is the next word's first key, as it is while
/// a final ん waits and that key can confirm it. A wrong key then counts
/// against the next word's first kana, not against ん, and stays there.
fn expects_next_word(state: &TypingTestState, matcher: &RomajiMatcher, config: &TypingTestConfig) -> bool {
    let index = state.current_word_index;
    matcher.is_pending_final_n()
        && index + 1 < state.words.len()
        && !holds_for_enter(state, index, config)
        && !guide_doubles_final_n(state, index, config)
}

/// The mistake key of a keystroke rejected now: the canonical spelling of
/// the kana whose character is expected, on the word `key` counts on or, per
/// [`expects_next_word`], on the next one.
pub(crate) fn expected_romaji_mistake_key(
    state: &TypingTestState,
    config: &TypingTestConfig,
    key: Option<&str>,
) -> Option<JsString> {
    let (index, keystrokes) = keystroke_target(state, key, config);
    let word = state.words.get(index)?;
    let detail = romaji_detail(config);
    let fresh = |word| RomajiMatcher::new(word, detail);
    let mut matcher = match keystrokes {
        Some(_) => current_matcher(state, word, detail),
        None => Cow::Owned(fresh(word)),
    };
    if keystrokes.is_some() && expects_next_word(state, &matcher, config) {
        matcher = Cow::Owned(fresh(state.words.get(index + 1)?));
    }
    matcher.current_segment_canonical_key().map(JsString::from)
}

/// The word a keystroke of `c` counts on, and the keys it already has: the
/// next word when `c` confirms a waiting ん, else the current one.
pub(crate) fn keystroke_target<'a>(
    state: &'a TypingTestState,
    c: Option<&str>,
    config: &TypingTestConfig,
) -> (usize, Option<&'a JsString>) {
    let confirms = |c| {
        state.current_word().is_some_and(|word| {
            let matcher = current_matcher(state, word, romaji_detail(config));
            confirms_pending_n(state, &matcher, c, config)
        })
    };
    match c {
        Some(c) if confirms(c) => (state.current_word_index + 1, None),
        _ => (state.current_word_index, Some(&state.romaji_keystrokes)),
    }
}

/// The character romaji judging expects of the next keystroke; `key` is the
/// one being judged, when known. While a final ん waits on its single "n",
/// that is the next word's first guide character, unless `key` is ん's own
/// second keystroke.
pub(crate) fn expected_romaji_char(
    state: &TypingTestState,
    config: &TypingTestConfig,
    key: Option<&str>,
) -> Option<JsString> {
    let (index, keystrokes) = keystroke_target(state, key, config);
    let word = state.words.get(index)?;
    let detail = romaji_detail(config);
    let matcher = match keystrokes {
        Some(_) => current_matcher(state, word, detail),
        None => Cow::Owned(RomajiMatcher::new(word, detail)),
    };
    let doubles = guide_doubles_final_n(state, index, config);
    // While an ん waits on its single "n", the guide can ask for its second
    // one, as before another ん, although what follows it is taken too.
    if let Some(key) = key
        && matcher.is_pending_n()
        && matcher.clone().into_owned().accept(key) != RomajiAccept::Reject
    {
        return Some(key.into());
    }
    if !matcher.is_pending_final_n() {
        return matcher.next_guide_char(doubles);
    }
    let own = matcher.next_guide_char(doubles);
    if own.is_some() || holds_for_enter(state, index, config) {
        return own;
    }
    let next = state.words.get(index + 1)?;
    RomajiMatcher::new(next, detail).next_guide_char(guide_doubles_final_n(state, index + 1, config))
}

/// The matcher of `word` after the accepted keys.
pub fn build_romaji_matcher(
    word: &JsString,
    keystrokes: &JsString,
    detail: Option<&RomajiDetailSettings>,
) -> RomajiMatcher {
    let mut matcher = RomajiMatcher::new(word, detail);
    for key in keystrokes.to_string_lossy().chars() {
        matcher.accept(key.encode_utf8(&mut [0; 4]));
    }
    matcher
}

/// Whether a finished word at a line end waits for Enter.
pub fn is_line_end_enter_required(config: &TypingTestConfig) -> bool {
    romaji_detail(config).and_then(|d| d.line_end_enter) != Some(false)
}

/// What a key does while romaji input judges the run. Space and Backspace do
/// nothing; Enter only commits a finished line-end word.
pub fn process_romaji_key(
    state: &mut TypingTestState,
    key: &str,
    config: &TypingTestConfig,
    language: &str,
    ctx: &mut RunContext<'_>,
) {
    if is_submit_key(key) {
        return;
    }
    if key == "Enter" {
        if state.status != RunStatus::Running {
            return;
        }
        let Some(word) = state.current_word() else { return };
        let word = word.clone();
        let matcher = current_matcher(state, &word, romaji_detail(config)).into_owned();
        if matcher.is_complete()
            && state.line_breaks.contains(&state.current_word_index)
            && is_line_end_enter_required(config)
        {
            // A final ん still waiting on its single "n" completes its segment
            // here.
            if matcher.is_pending_final_n() {
                let rest = js::slice(&word, matcher.completed_kana_count(), js::len(&word));
                complete_segment(state, &rest);
            }
            commit_romaji_word(state, &matcher, config, language, ctx);
        }
        return;
    }
    let c = JsString::from(key);
    if key == "Backspace" || js::len(&c) != 1 {
        return;
    }
    if state.status == RunStatus::Waiting {
        state.status = RunStatus::Running;
        state.start_clock(ctx.now, 0.0);
    }
    handle_romaji_char(state, key, config, language, ctx);
}

/// Moves past the current word, keeping the romaji it was typed with.
fn commit_romaji_word(
    state: &mut TypingTestState,
    matcher: &RomajiMatcher,
    config: &TypingTestConfig,
    language: &str,
    ctx: &mut RunContext<'_>,
) {
    let Some(word) = state.current_word().cloned() else { return };
    let typed = matcher.typed_romaji().into();
    state.word_results.push(WordResult { word, typed, correct: true });
    state.current_input = "".into();
    state.romaji_keystrokes = "".into();
    state.missed_positions.clear();
    state.current_word_index += 1;
    state.romaji_segment_erred = std::mem::take(&mut state.romaji_next_segment_erred);
    state.advance_after_word(config, language, ctx);
}

/// Counts one mistake for a finished segment that had a rejected key in it.
fn complete_segment(state: &mut TypingTestState, kana: &JsString) {
    if state.romaji_segment_erred {
        js::add_to(&mut state.mistakes, &canonical_romaji(kana).into(), 1.0);
        state.romaji_segment_erred = false;
    }
}

/// One printable key: counted as a correct or incorrect character, and a
/// finished segment with a rejected key in it as one mistake.
fn handle_romaji_char(
    state: &mut TypingTestState,
    c: &str,
    config: &TypingTestConfig,
    language: &str,
    ctx: &mut RunContext<'_>,
) {
    let Some(word) = state.current_word().cloned() else { return };
    let detail = romaji_detail(config);
    let mut matcher = state.matcher.take(&word, &state.romaji_keystrokes, detail);
    let before = matcher.completed_kana_count();
    let result = matcher.accept(c);
    if result == RomajiAccept::Reject {
        // This key starts the next word and takes the waiting ん with it.
        if confirms_pending_n(state, &matcher, c, config) {
            complete_segment(state, &js::slice(&word, before, js::len(&word)));
            commit_romaji_word(state, &matcher, config, language, ctx);
            handle_romaji_char(state, c, config, language, ctx);
            return;
        }
        state.incorrect_chars += 1.0;
        if expects_next_word(state, &matcher, config) {
            state.romaji_next_segment_erred = true;
        } else {
            state.romaji_segment_erred = true;
        }
        state.matcher.keep(word, state.romaji_keystrokes.clone(), detail, matcher);
        return;
    }
    let after = matcher.completed_kana_count();
    if after > before {
        complete_segment(state, &js::slice(&word, before, after));
    }
    state.correct_chars += 1.0;
    state.confirmed_chars += 1.0;
    state.romaji_keystrokes = js::concat(&state.romaji_keystrokes, &c.into());

    if finishes_word(result, &matcher, state, config) {
        // A final ん taken at its single "n" completes its segment only now.
        if result != RomajiAccept::Complete {
            complete_segment(state, &js::slice(&word, after, js::len(&word)));
        }
        commit_romaji_word(state, &matcher, config, language, ctx);
    } else {
        state.matcher.keep(word, state.romaji_keystrokes.clone(), detail, matcher);
    }
}

/// The canonical spelling of every word of the run, for the guide
/// ([`cased_word`] gives the display case). It only changes with the word
/// list.
pub fn build_romaji_words_table(
    config: &TypingTestConfig,
    language: &str,
    state: &TypingTestState,
) -> Option<Arc<[JsString]>> {
    if !is_romaji_input_active(config, language, Some(state.romaji_capable)) {
        return None;
    }
    let detail = romaji_detail(config);
    let spelled = |(index, word)| {
        let doubles = guide_doubles_final_n(state, index, config);
        JsString::from(RomajiMatcher::new(word, detail).remaining_guide(doubles))
    };
    Some(state.words.iter().enumerate().map(spelled).collect())
}

/// A word of the guide in the display case.
pub fn cased_word(word: &JsString, style: Option<RomajiCaseStyle>) -> JsString {
    match style {
        None | Some(RomajiCaseStyle::Lower) => word.clone(),
        Some(RomajiCaseStyle::Upper) => JsString::from(word.to_string_lossy().to_uppercase()),
        Some(RomajiCaseStyle::Capital) => capitalize(word),
    }
}

/// How far the current word is typed.
#[derive(Debug, Clone, PartialEq)]
pub struct RomajiProgress {
    pub typed: JsString,
    pub remaining: JsString,
    pub kana_completed: usize,
    /// The number of guide lines.
    pub line_count: f64,
    pub show_row: bool,
    /// The word's final ん waits on a single "n" and the next keystroke is
    /// the next word's first: show that word, whatever `line_count` is.
    pub next_word_due: bool,
}

pub fn build_romaji_guide_progress(
    config: &TypingTestConfig,
    language: &str,
    state: &TypingTestState,
) -> Option<RomajiProgress> {
    if !is_romaji_input_active(config, language, Some(state.romaji_capable)) {
        return None;
    }
    let word = state.current_word()?;
    let detail = romaji_detail(config);
    let matcher = current_matcher(state, word, detail);
    let line_count = detail.and_then(|d| d.guide_line_count).unwrap_or(1.0);
    let index = state.current_word_index;
    let remaining = matcher.remaining_guide(guide_doubles_final_n(state, index, config));
    let next_word_due = remaining.is_empty() && expects_next_word(state, &matcher, config);
    Some(RomajiProgress {
        next_word_due,
        typed: matcher.typed_romaji().into(),
        remaining: remaining.into(),
        kana_completed: matcher.completed_kana_count(),
        line_count,
        show_row: line_count > 0.0,
    })
}

/// The romaji guide as it is shown: the progress and the spelling of every
/// word of the run.
#[derive(Debug, Clone, PartialEq)]
pub struct RomajiGuide {
    pub typed: JsString,
    pub remaining: JsString,
    pub kana_completed: usize,
    pub words: Arc<[JsString]>,
    pub line_count: f64,
    pub show_row: bool,
    /// See [`RomajiProgress::next_word_due`].
    pub next_word_due: bool,
}

impl RomajiGuide {
    /// `words` is the table of [`build_romaji_words_table`], already in the
    /// display case; `style` is applied to the progress here. The case never
    /// changes what is accepted.
    pub fn new(progress: RomajiProgress, words: Arc<[JsString]>, style: Option<RomajiCaseStyle>) -> Self {
        let mut guide = Self {
            typed: progress.typed,
            remaining: progress.remaining,
            kana_completed: progress.kana_completed,
            words,
            line_count: progress.line_count,
            show_row: progress.show_row,
            next_word_due: progress.next_word_due,
        };
        // Capitalized, the rest of a word already begun stays lowercase.
        let begun = style == Some(RomajiCaseStyle::Capital) && !guide.typed.is_empty();
        guide.typed = cased_word(&guide.typed, style);
        if !begun {
            guide.remaining = cased_word(&guide.remaining, style);
        }
        guide
    }
}
