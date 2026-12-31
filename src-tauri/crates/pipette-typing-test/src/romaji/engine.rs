// SPDX-License-Identifier: GPL-2.0-or-later
//! The keystroke matcher of the kana word packs. A kana accepts several
//! spellings, and two kana can be typed as one chunk or one by one, so the
//! matcher walks the word one segment at a time and narrows, key by key,
//! the spellings that are still alive. Where a finished spelling is also the
//! start of a longer one (ん as "n"), the next key decides.

use std::borrow::Cow;
use std::sync::{Arc, OnceLock};

use pipette_js_json::JsString;

use crate::config::{RomajiDetailSettings, RomajiStyle};
use crate::js;
use crate::kana_script::{hiragana_points, is_romaji_punctuation};
use crate::romaji::tables::{KANA_TABLE, PUNCTUATION_TABLE, SPELLING_STYLES};

/// っ typed on its own rather than as a doubled consonant.
const SOKUON_EXPLICIT_PATTERNS: [&str; 4] = ["xtu", "ltu", "ltsu", "xtsu"];
const N_PATTERNS_SINGLE_OR_DOUBLE: [&str; 4] = ["n", "nn", "xn", "n'"];
const N_PATTERNS_DOUBLE_ONLY: [&str; 3] = ["nn", "xn", "n'"];
/// The kana before which ん needs more than one "n".
const N_CONTEXT_REQUIRES_DOUBLE_TAP: &str = "あいうえおぁぃぅぇぉなにぬねのやゆよゃゅょ";

/// The order that decides between guide styles that both tag a spelling of
/// one segment.
const GUIDE_STYLE_PRIORITY: [RomajiStyle; 12] = [
    RomajiStyle::Kunrei,
    RomajiStyle::C,
    RomajiStyle::Q,
    RomajiStyle::Digraph,
    RomajiStyle::W,
    RomajiStyle::V,
    RomajiStyle::F,
    RomajiStyle::Ye,
    RomajiStyle::Xn,
    RomajiStyle::NApos,
    RomajiStyle::XSmall,
    RomajiStyle::LSmall,
];

/// A set of styles as bits.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct StyleSet(u16);

impl StyleSet {
    fn new(styles: Option<&Vec<RomajiStyle>>) -> Self {
        Self(styles.map_or(0, |s| s.iter().fold(0, |bits, &style| bits | 1 << style as u16)))
    }

    fn is_empty(self) -> bool {
        self.0 == 0
    }

    fn has(self, style: RomajiStyle) -> bool {
        self.0 & (1 << style as u16) != 0
    }
}

fn style_of(scope: &str, pattern: &str) -> Option<RomajiStyle> {
    let at = SPELLING_STYLES.binary_search_by_key(&(scope, pattern), |&(s, p, _)| (s, p)).ok()?;
    Some(SPELLING_STYLES[at].2)
}

fn kana_spellings(key: &str) -> Option<&'static [&'static str]> {
    let at = KANA_TABLE.binary_search_by_key(&key, |&(k, _)| k).ok()?;
    Some(KANA_TABLE[at].1)
}

struct SegmentOption<'a> {
    /// The kana this option consumes.
    length: usize,
    patterns: Vec<Cow<'a, str>>,
    /// The key of the patterns in `SPELLING_STYLES`.
    scope: Cow<'a, str>,
}

#[derive(Clone)]
struct FlatPattern<'a> {
    pattern: Cow<'a, str>,
    length: usize,
    scope: Cow<'a, str>,
}

/// The spellings without a disabled style. An entry that would be left
/// without any keeps its first one, unless `allow_empty`.
fn filter_by_style<'a>(
    scope: &str,
    patterns: &[&'a str],
    disabled: StyleSet,
    allow_empty: bool,
) -> Vec<Cow<'a, str>> {
    let all = || patterns.iter().map(|&p| Cow::Borrowed(p)).collect();
    if disabled.is_empty() {
        return all();
    }
    let filtered: Vec<Cow<'a, str>> = patterns
        .iter()
        .filter(|&&p| style_of(scope, p).is_none_or(|style| !disabled.has(style)))
        .map(|&p| Cow::Borrowed(p))
        .collect();
    if !filtered.is_empty() || allow_empty {
        return filtered;
    }
    patterns.iter().take(1).map(|&p| Cow::Borrowed(p)).collect()
}

/// The spellings that start a doubled consonant: っ then "te" is "tte", and
/// a "ch" spelling also takes a "t" in front.
fn doubled_patterns<'a>(option: &SegmentOption<'_>) -> Vec<Cow<'a, str>> {
    let mut doubled = Vec::new();
    for pattern in &option.patterns {
        let Some(first) = pattern.chars().next() else { continue };
        if first.is_ascii_lowercase() && !"aiueon".contains(first) {
            doubled.push(Cow::Owned(format!("{first}{pattern}")));
            if pattern.starts_with("ch") {
                doubled.push(Cow::Owned(format!("t{pattern}")));
            }
        }
    }
    doubled
}

fn sokuon_options(kana: &[String], index: usize, disabled: StyleSet) -> Vec<SegmentOption<'_>> {
    let mut options = vec![SegmentOption {
        length: 1,
        patterns: filter_by_style("っ", &SOKUON_EXPLICIT_PATTERNS, disabled, false),
        scope: Cow::Borrowed("っ"),
    }];
    if let Some(next) = kana.get(index + 1)
        && next != "ん"
        && next != "っ"
    {
        for next_option in segment_options(kana, index + 1, disabled) {
            let patterns = doubled_patterns(&next_option);
            if !patterns.is_empty() {
                options.push(SegmentOption {
                    length: 1 + next_option.length,
                    patterns,
                    scope: next_option.scope,
                });
            }
        }
    }
    options
}

/// Every group of spellings that can start at `index`; at least one while
/// `index` is inside the word.
fn segment_options(kana: &[String], index: usize, disabled: StyleSet) -> Vec<SegmentOption<'_>> {
    let Some(current) = kana.get(index) else { return Vec::new() };
    let current = current.as_str();
    if current == "ん" {
        let requires_double =
            kana.get(index + 1).is_some_and(|next| N_CONTEXT_REQUIRES_DOUBLE_TAP.contains(next.as_str()));
        let base: &[&str] =
            if requires_double { &N_PATTERNS_DOUBLE_ONLY } else { &N_PATTERNS_SINGLE_OR_DOUBLE };
        let patterns = filter_by_style("ん", base, disabled, false);
        return vec![SegmentOption { length: 1, patterns, scope: Cow::Borrowed("ん") }];
    }
    if current == "っ" {
        return sokuon_options(kana, index, disabled);
    }

    let mut options = Vec::new();
    if let Some(next) = kana.get(index + 1) {
        let key = format!("{current}{next}");
        if let Some(digraph) = kana_spellings(&key) {
            // A digraph of one tagged family can end up without spellings:
            // the kana typed one by one then carry the segment.
            let patterns = filter_by_style(&key, digraph, disabled, true);
            if !patterns.is_empty() {
                options.push(SegmentOption { length: 2, patterns, scope: Cow::Owned(key) });
            }
        }
    }
    if let Some(single) = kana_spellings(current) {
        let patterns = filter_by_style(current, single, disabled, false);
        options.push(SegmentOption { length: 1, patterns, scope: Cow::Borrowed(current) });
    }
    if options.is_empty() && is_romaji_punctuation(current) {
        if let Some(&(_, patterns)) = PUNCTUATION_TABLE.iter().find(|&&(k, _)| k == current) {
            let patterns = patterns.iter().map(|&p| Cow::Borrowed(p)).collect();
            options.push(SegmentOption { length: 1, patterns, scope: Cow::Borrowed(current) });
        }
    }
    if options.is_empty() {
        let patterns = vec![Cow::Borrowed(current)];
        options.push(SegmentOption { length: 1, patterns, scope: Cow::Borrowed(current) });
    }
    options
}

fn flat_patterns(kana: &[String], index: usize, disabled: StyleSet) -> Vec<FlatPattern<'_>> {
    let mut flat = Vec::new();
    for option in segment_options(kana, index, disabled) {
        for pattern in option.patterns {
            flat.push(FlatPattern { pattern, length: option.length, scope: option.scope.clone() });
        }
    }
    flat
}

/// The candidate that consumes the most kana, the first of those.
fn pick_winner<'a, 'b>(candidates: &'b [FlatPattern<'a>]) -> Option<&'b FlatPattern<'a>> {
    let mut winner = candidates.first()?;
    for candidate in candidates {
        if candidate.length > winner.length {
            winner = candidate;
        }
    }
    Some(winner)
}

/// The candidate the guide shows: of a preferred style when one tags any,
/// else for the small-kana styles the shortest segment (which leads into the
/// decomposed spelling), else [`pick_winner`].
fn pick_guide_winner<'a>(candidates: &[FlatPattern<'a>], guide: StyleSet) -> Option<FlatPattern<'a>> {
    if !guide.is_empty() {
        for style in GUIDE_STYLE_PRIORITY.into_iter().filter(|&s| guide.has(s)) {
            let preferred: Vec<_> = candidates
                .iter()
                .filter(|c| style_of(&c.scope, &c.pattern) == Some(style))
                .cloned()
                .collect();
            if !preferred.is_empty() {
                return pick_winner(&preferred).cloned();
            }
        }
        if guide.has(RomajiStyle::XSmall) || guide.has(RomajiStyle::LSmall) {
            let mut shortest = candidates.first()?;
            for candidate in candidates {
                if candidate.length < shortest.length {
                    shortest = candidate;
                }
            }
            return Some(shortest.clone());
        }
    }
    pick_winner(candidates).cloned()
}

fn representative_at<'a>(
    kana: &'a [String],
    index: usize,
    buffer: &str,
    disabled: StyleSet,
    guide: StyleSet,
    double_final_n: bool,
    shown: bool,
) -> Option<FlatPattern<'a>> {
    let skip_single_n = skips_single_n(kana, index, double_final_n, shown);
    let mut alive = flat_patterns(kana, index, disabled);
    alive.retain(|f| f.pattern.starts_with(buffer) && !(skip_single_n && f.pattern == "n"));
    pick_guide_winner(&alive, guide)
}

/// The winning spelling of each segment from `index` on.
fn canonical_segments_from(
    kana: &[String],
    mut index: usize,
    disabled: StyleSet,
    guide: StyleSet,
) -> Vec<String> {
    let mut segments = Vec::new();
    while index < kana.len() {
        let Some(winner) = representative_at(kana, index, "", disabled, guide, false, false) else {
            break;
        };
        segments.push(winner.pattern.into_owned());
        index += winner.length;
    }
    segments
}

/// The same spelling of a kana text, whatever the user typed: the key a
/// mistake of that text is counted under.
pub fn canonical_romaji(kana: &JsString) -> String {
    canonical_romaji_segments(kana).concat()
}

/// [`canonical_romaji`] in its segments, "きゃっぷ" as `["kya", "p", "pu"]`.
pub fn canonical_romaji_segments(kana: &JsString) -> Vec<String> {
    let kana = hiragana_points(kana);
    canonical_segments_from(&kana, 0, StyleSet::default(), StyleSet::default())
}

/// The spelling that is exactly `buffer` at `index`.
fn exact_winner_at<'a>(
    kana: &'a [String],
    index: usize,
    buffer: &str,
    disabled: StyleSet,
) -> Option<FlatPattern<'a>> {
    let mut exact = flat_patterns(kana, index, disabled);
    exact.retain(|f| f.pattern == buffer);
    pick_winner(&exact).cloned()
}

struct Step {
    complete: bool,
    position: usize,
    buffer: String,
    committed: String,
}

/// `buffer` with `c` added, resolved against the spellings at `index`.
fn step_at(kana: &[String], index: usize, buffer: &str, c: &str, disabled: StyleSet) -> Option<Step> {
    let new_buffer = format!("{buffer}{c}");
    let mut alive = flat_patterns(kana, index, disabled);
    alive.retain(|f| f.pattern.starts_with(&new_buffer));
    if alive.is_empty() {
        return None;
    }
    let has_longer = alive.iter().any(|f| f.pattern.len() > new_buffer.len());
    let exact: Vec<_> = alive.into_iter().filter(|f| f.pattern == new_buffer.as_str()).collect();
    match pick_winner(&exact) {
        Some(winner) if !has_longer => Some(Step {
            complete: true,
            position: index + winner.length,
            buffer: String::new(),
            committed: winner.pattern.to_string(),
        }),
        _ => Some(Step { complete: false, position: index, buffer: new_buffer, committed: String::new() }),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RomajiAccept {
    /// The key goes on the segment being typed.
    Accept,
    /// No spelling takes the key; nothing changes.
    Reject,
    /// The key finishes a segment.
    Complete,
}

impl RomajiAccept {
    pub fn as_str(self) -> &'static str {
        match self {
            RomajiAccept::Accept => "accept",
            RomajiAccept::Reject => "reject",
            RomajiAccept::Complete => "complete",
        }
    }
}

/// The canonical segmentation of a word from its start, with where in the
/// spelling each segment begins.
#[derive(Debug)]
struct Chain {
    spelling: String,
    offsets: Vec<Option<usize>>,
}

/// Whether the single "n" at `index` is left out: for a word-final ん that no
/// following keystroke could confirm, and in a `shown` spelling before another
/// ん, whose "n" would complete this one's into one ん.
fn skips_single_n(kana: &[String], index: usize, double_final_n: bool, shown: bool) -> bool {
    let is_n = |i: usize| kana.get(i).is_some_and(|k| k == "ん");
    is_n(index) && ((double_final_n && index + 1 == kana.len()) || (shown && is_n(index + 1)))
}

/// The matcher of one word.
#[derive(Debug, Clone)]
pub struct RomajiMatcher {
    word: JsString,
    kana: Vec<String>,
    disabled: StyleSet,
    guide: StyleSet,
    position: usize,
    buffer: String,
    typed: String,
    /// Built when the guide is first asked for; the second with a final ん
    /// spelled by two keys.
    chains: Arc<[OnceLock<Chain>; 2]>,
}

impl RomajiMatcher {
    /// A matcher with the spelling settings of `detail`: the disabled
    /// styles limit what is accepted, the guide styles only what is shown.
    pub fn new(word: &JsString, detail: Option<&RomajiDetailSettings>) -> Self {
        Self {
            word: word.clone(),
            kana: hiragana_points(word),
            disabled: StyleSet::new(detail.and_then(|d| d.disabled_styles.as_ref())),
            guide: StyleSet::new(detail.and_then(|d| d.guide_styles.as_ref())),
            position: 0,
            buffer: String::new(),
            typed: String::new(),
            chains: Arc::default(),
        }
    }

    /// Feeds one keystroke.
    pub fn accept(&mut self, c: &str) -> RomajiAccept {
        let Some((step, typed)) = self.try_consume(c) else { return RomajiAccept::Reject };
        self.position = step.position;
        self.buffer = step.buffer;
        self.typed = typed;
        if step.complete { RomajiAccept::Complete } else { RomajiAccept::Accept }
    }

    fn try_consume(&self, c: &str) -> Option<(Step, String)> {
        if self.position >= self.kana.len() {
            return None;
        }
        let kana = &self.kana;
        if let Some(step) = step_at(kana, self.position, &self.buffer, c, self.disabled) {
            let typed = format!("{}{}", self.typed, step.committed);
            return Some((step, typed));
        }
        // The key does not go on this segment. When what is typed already
        // spells it (ん's "n"), commit it and give the key to the next one.
        if self.buffer.is_empty() {
            return None;
        }
        let mut winner = exact_winner_at(kana, self.position, &self.buffer, self.disabled)
            .map(|w| (w.pattern.into_owned(), w.length));
        // As the mozc composer: a pending "n" becomes ん on a consonant
        // that none of ん's spellings can go on with.
        let mut chars = c.chars();
        let consonant = matches!(
            (chars.next(), chars.next()),
            (Some('b'..='d' | 'f'..='h' | 'j'..='m' | 'p'..='t' | 'v'..='x' | 'z'), None)
        );
        if winner.is_none()
            && self.buffer == "n"
            && kana.get(self.position).is_some_and(|k| k == "ん")
            && consonant
        {
            winner = Some(("n".to_owned(), 1));
        }
        let (pattern, length) = winner?;
        let next_position = self.position + length;
        if next_position >= kana.len() {
            return None;
        }
        let step = step_at(kana, next_position, "", c, self.disabled)?;
        let typed = format!("{}{pattern}{}", self.typed, step.committed);
        Some((step, typed))
    }

    /// The romaji of the finished segments and the keys of this one.
    pub fn typed_romaji(&self) -> String {
        format!("{}{}", self.typed, self.buffer)
    }

    fn winner(&self, double_final_n: bool, shown: bool) -> Option<FlatPattern<'_>> {
        let (disabled, guide) = (self.disabled, self.guide);
        representative_at(&self.kana, self.position, &self.buffer, disabled, guide, double_final_n, shown)
    }

    /// The winning spelling at `index`, with nothing of it typed.
    fn guide_at(&self, index: usize, double_final_n: bool) -> Option<FlatPattern<'_>> {
        representative_at(&self.kana, index, "", self.disabled, self.guide, double_final_n, true)
    }

    /// The spelling of the rest of the word, going on with what is typed.
    /// `double_final_n` spells a word-final ん by two keys, as is needed
    /// when the following keystroke cannot confirm a single "n".
    pub fn remaining_guide(&self, double_final_n: bool) -> String {
        if self.position >= self.kana.len() {
            return String::new();
        }
        let Some(winner) = self.winner(double_final_n, true) else { return String::new() };
        let mut out = winner.pattern.get(self.buffer.len()..).unwrap_or_default().to_owned();
        self.push_spelling_from(self.position + winner.length, double_final_n, &mut out);
        out
    }

    fn chain(&self, double_final_n: bool) -> &Chain {
        self.chains[usize::from(double_final_n)].get_or_init(|| {
            let mut chain = Chain { spelling: String::new(), offsets: vec![None; self.kana.len()] };
            let mut index = 0;
            while let Some(offset) = chain.offsets.get_mut(index) {
                *offset = Some(chain.spelling.len());
                let Some(winner) = self.guide_at(index, double_final_n) else { break };
                chain.spelling.push_str(&winner.pattern);
                index += winner.length;
            }
            chain
        })
    }

    /// Adds the winning spellings from `index` on. They are those of
    /// [`Self::chain`] from the first position both pass through.
    fn push_spelling_from(&self, mut index: usize, double_final_n: bool, out: &mut String) {
        let chain = self.chain(double_final_n);
        while index < self.kana.len() {
            if let Some(Some(offset)) = chain.offsets.get(index) {
                out.push_str(chain.spelling.get(*offset..).unwrap_or_default());
                return;
            }
            let Some(winner) = self.guide_at(index, double_final_n) else { return };
            out.push_str(&winner.pattern);
            index += winner.length;
        }
    }

    /// The first code unit of [`Self::remaining_guide`], without building
    /// the rest of it.
    pub fn next_guide_char(&self, double_final_n: bool) -> Option<JsString> {
        if self.position >= self.kana.len() {
            return None;
        }
        let winner = self.winner(double_final_n, true)?;
        let rest = winner.pattern.get(self.buffer.len()..).unwrap_or_default();
        if !rest.is_empty() {
            return js::char_at(&rest.into(), 0);
        }
        let following = self.guide_at(self.position + winner.length, double_final_n)?;
        js::char_at(&following.pattern.into_owned().into(), 0)
    }

    /// Whether a single "n" has been typed for an ん that a second one can
    /// still follow.
    pub fn is_pending_n(&self) -> bool {
        self.buffer == "n" && self.kana.get(self.position).is_some_and(|k| k == "ん")
    }

    /// Whether the word's final kana is ん with a single "n" typed for it:
    /// the word is complete, but a second "n" can still follow.
    pub fn is_pending_final_n(&self) -> bool {
        self.buffer == "n"
            && self.position + 1 == self.kana.len()
            && self.kana.get(self.position).is_some_and(|k| k == "ん")
    }

    pub fn is_complete(&self) -> bool {
        if self.position >= self.kana.len() {
            return true;
        }
        if self.buffer.is_empty() {
            return false;
        }
        // A word-final ん is finished by a single "n".
        exact_winner_at(&self.kana, self.position, &self.buffer, self.disabled)
            .is_some_and(|w| self.position + w.length >= self.kana.len())
    }

    /// The kana of the finished segments.
    pub fn completed_kana_count(&self) -> usize {
        self.position
    }

    /// The mistake key of the segment being typed.
    pub fn current_segment_canonical_key(&self) -> Option<String> {
        if self.position >= self.kana.len() {
            return None;
        }
        let winner = self.winner(false, false)?;
        let segment = js::slice(&self.word, self.position, self.position + winner.length);
        Some(canonical_romaji(&segment))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ん before a small ya needs "nn", but any consonant ends a single "n".
    #[test]
    fn a_pending_n_is_taken_on_each_consonant_nothing_else_goes_on_with() {
        for (word, next) in [("んゃ", "x"), ("んぁ", "l")] {
            let mut matcher = RomajiMatcher::new(&word.into(), None);
            assert_ne!(matcher.accept("n"), RomajiAccept::Reject);
            assert_ne!(matcher.accept(next), RomajiAccept::Reject, "{word}");
            assert_eq!(matcher.completed_kana_count(), 1);
        }
    }
}
