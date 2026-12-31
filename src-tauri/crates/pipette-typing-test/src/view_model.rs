// SPDX-License-Identifier: GPL-2.0-or-later
//! The decisions of the test view that do not draw: lines, the reading
//! window, and the figures of the stats row.

use crate::config::{Mode, TypingTestConfig};
use crate::js;
use crate::run_state::TypingTestState;

/// The lines a view realized for a run, `None` when not measured. A reader
/// has to check the run id and word count before using them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineSnapshot {
    pub run_id: String,
    pub word_count: usize,
    pub lines: Option<Vec<Vec<usize>>>,
}

/// The word indexes of each line of a text with line breaks.
pub fn group_into_lines<'a>(
    word_count: usize,
    line_breaks: impl IntoIterator<Item = &'a usize>,
) -> Vec<Vec<usize>> {
    let breaks: std::collections::BTreeSet<usize> = line_breaks.into_iter().copied().collect();
    let mut lines = Vec::new();
    let mut current = Vec::new();
    for i in 0..word_count {
        current.push(i);
        if breaks.contains(&i) {
            lines.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// The line a word is on; the last line for an index past the words.
pub fn row_index_for_word(lines: &[Vec<usize>], word_index: usize) -> usize {
    lines.iter().position(|line| line.contains(&word_index)).unwrap_or(lines.len().saturating_sub(1))
}

/// Measured word tops grouped into visual rows.
pub fn group_by_offset_top(offset_tops: &[f64]) -> Vec<Vec<usize>> {
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut top = None;
    for (i, &offset) in offset_tops.iter().enumerate() {
        match rows.last_mut() {
            Some(row) if top == Some(offset) => row.push(i),
            _ => rows.push(vec![i]),
        }
        top = Some(offset);
    }
    rows
}

/// The height of the reading window for `display_lines` lines, from the
/// bottom of each line, at least `min_height`.
pub fn logical_window_height(row_bottoms: &[f64], display_lines: usize, min_height: f64) -> f64 {
    let index = display_lines.min(row_bottoms.len()).saturating_sub(1);
    row_bottoms.get(index).map_or(min_height, |&bottom| js::max(min_height, bottom))
}

/// Whether to mark line ends: the text has lines, and Enter is needed there
/// (romaji and kana input can turn that off).
pub fn show_line_end_glyph(has_real_lines: bool, guide_shown: bool, line_end_enter: Option<bool>) -> bool {
    has_real_lines && (!guide_shown || line_end_enter != Some(false))
}

/// The lines the romaji or kana guide shows: the current one and those
/// after it.
pub fn guide_lines(lines: &[Vec<usize>], current_word_index: usize, line_count: usize) -> &[Vec<usize>] {
    let start = row_index_for_word(lines, current_word_index).min(lines.len());
    let end = start.saturating_add(line_count).min(lines.len());
    lines.get(start..end).unwrap_or_default()
}

/// The typed and total characters of an imported text or sentence run
/// (separators included); `None` in the other modes.
pub fn char_progress(state: &TypingTestState, config: &TypingTestConfig) -> Option<(usize, usize)> {
    if !matches!(config.mode, Mode::FileImport { .. } | Mode::Tatoeba { .. }) {
        return None;
    }
    let words: usize = state.words.iter().map(js::len).sum();
    let separators = state.words.len().saturating_sub(1);
    let total = words + separators;
    let done: usize = state.words.iter().take(state.current_word_index).map(js::len).sum();
    let typed = js::len(&state.current_input) + done + state.current_word_index.min(separators);
    Some((typed.min(total), total))
}

/// The time the stats row shows: what is left of a time-bounded run, else
/// what has passed.
pub fn display_seconds(config: &TypingTestConfig, elapsed: f64, remaining: Option<f64>) -> f64 {
    match remaining {
        Some(remaining) if config.is_time_bounded() => remaining,
        _ => elapsed,
    }
}

/// The guide lines with the next word added to the current word's line when
/// it is due ([`crate::romaji::input::RomajiGuide::next_word_due`]) and no
/// line shows it.
pub fn with_due_word(
    mut lines: Vec<Vec<usize>>,
    current_word_index: usize,
    next_word_due: bool,
) -> Vec<Vec<usize>> {
    let next = current_word_index + 1;
    if next_word_due
        && !lines.iter().any(|line| line.contains(&next))
        && let Some(line) = lines.iter_mut().find(|line| line.contains(&current_word_index))
    {
        line.push(next);
    }
    lines
}

/// How many words from the current one the guide row shows when it has no
/// lines: `line_count`, and the next word at least when it is due.
pub fn guide_row_words(line_count: f64, next_word_due: bool) -> f64 {
    crate::js::max(line_count, if next_word_due { 2.0 } else { 1.0 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run_state::{RunStatus, TypingTestState};
    use crate::words::supply::WordsForConfig;

    #[test]
    fn line_ends_are_marked_while_enter_is_needed_there() {
        assert!(!show_line_end_glyph(false, false, None));
        assert!(show_line_end_glyph(true, false, Some(false)));
        assert!(show_line_end_glyph(true, true, None));
        assert!(!show_line_end_glyph(true, true, Some(false)));
    }

    #[test]
    fn the_guide_shows_the_current_line_and_those_after() {
        let lines = vec![vec![0, 1], vec![2], vec![3]];
        assert_eq!(guide_lines(&lines, 2, 1), [vec![2]]);
        assert_eq!(guide_lines(&lines, 0, 5), lines);
        assert_eq!(guide_lines(&lines, 9, 2), [vec![3]]);
        assert!(guide_lines(&lines, 0, 0).is_empty());
        assert!(guide_lines(&[], 0, 2).is_empty());
    }

    #[test]
    fn imported_texts_count_progress_in_characters() {
        let words = WordsForConfig { words: vec!["ab".into(), "cde".into()], ..WordsForConfig::default() };
        let mut state = TypingTestState::fresh(words, RunStatus::Running, None, "r".into());
        let file = TypingTestConfig::new(Mode::FileImport { text_id: "t".into() });
        assert_eq!(char_progress(&state, &TypingTestConfig::default()), None);
        assert_eq!(char_progress(&state, &file), Some((0, 6)));
        state.current_word_index = 1;
        state.current_input = "c".into();
        assert_eq!(char_progress(&state, &file), Some((4, 6)));
        state.current_word_index = 2;
        state.current_input = "".into();
        assert_eq!(char_progress(&state, &file), Some((6, 6)));
    }

    #[test]
    fn a_due_word_is_shown_beside_the_current_one() {
        let lines = vec![vec![0, 1], vec![2]];
        assert_eq!(with_due_word(vec![vec![0, 1]], 1, true), [vec![0, 1, 2]]);
        assert_eq!(with_due_word(vec![vec![0, 1]], 1, false), [vec![0, 1]]);
        assert_eq!(with_due_word(lines.clone(), 1, true), lines);
        assert_eq!(guide_row_words(1.0, true), 2.0);
        assert_eq!(guide_row_words(3.0, true), 3.0);
        assert_eq!(guide_row_words(0.0, false), 1.0);
    }
}
