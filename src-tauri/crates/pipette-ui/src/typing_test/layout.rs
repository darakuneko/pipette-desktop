// SPDX-License-Identifier: GPL-2.0-or-later
//! Where the words go: the rows of the reading window, as the flex wrapping
//! of the shipped app lays them out. Only the rows in view are drawn, so a
//! long run costs a key press no more than a short one.

use std::ops::Range;

/// Characters `from..to` (code points) of a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piece {
    pub word: usize,
    pub from: usize,
    pub to: usize,
}

/// One visual row.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Row {
    /// The line the row belongs to.
    pub line: usize,
    pub pieces: Vec<Piece>,
    /// The code indentation of the line stands before the pieces.
    pub indent: bool,
    /// The `⏎` of a line end follows the pieces.
    pub line_end: bool,
}

/// The words laid out into rows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    /// The word indexes of each line: the text's own lines, or else one per
    /// row of the wrapping.
    pub lines: Vec<Vec<usize>>,
    pub rows: Vec<Row>,
    /// The first row of each line, and the row count at the end.
    pub line_rows: Vec<usize>,
}

/// What the layout is made of.
pub struct LayoutInput<'a> {
    pub words: &'a [Vec<char>],
    /// The text's own lines; `None` wraps the words as one flow.
    pub lines: Option<&'a [Vec<usize>]>,
    /// The width of each line's indentation.
    pub indents: &'a [f32],
    /// The width of the `⏎` after every line but the last, when shown.
    pub line_end: Option<f32>,
    pub width: f32,
    /// The space between two words.
    pub gap: f32,
}

struct Wrapper {
    rows: Vec<Row>,
    row: Row,
    used: f32,
    width: f32,
    gap: f32,
}

impl Wrapper {
    fn fits(&self, item: f32) -> bool {
        self.row.pieces.is_empty() && !self.row.indent || self.used + self.gap + item <= self.width
    }

    fn advance(&mut self, item: f32) {
        if !self.row.pieces.is_empty() {
            self.used += self.gap;
        }
        self.used += item;
    }

    fn close(&mut self) {
        if !self.row.pieces.is_empty() || self.row.indent || self.row.line_end {
            let line = self.row.line;
            self.rows.push(std::mem::replace(&mut self.row, Row { line, ..Row::default() }));
        }
        self.used = 0.;
    }

    fn word(&mut self, word: usize, chars: &[char], advance: &mut dyn FnMut(char) -> f32) {
        let width: f32 = chars.iter().map(|&c| advance(c)).sum();
        if !self.fits(width) {
            self.close();
        }
        if width <= self.width {
            self.advance(width);
            self.row.pieces.push(Piece { word, from: 0, to: chars.len() });
            return;
        }
        // A word wider than a row takes rows of its own and breaks inside
        // them (`min-w-0 break-all`).
        self.close();
        let mut from = 0;
        let mut used = 0.;
        for (at, &c) in chars.iter().enumerate() {
            let step = advance(c);
            if at > from && used + step > self.width {
                self.row.pieces.push(Piece { word, from, to: at });
                self.close();
                (from, used) = (at, 0.);
            }
            used += step;
        }
        self.row.pieces.push(Piece { word, from, to: chars.len() });
        // Nothing shares the row of a broken word.
        self.used = self.width;
    }
}

/// Lays the words out; `advance` is the width of a character.
pub fn layout(input: &LayoutInput<'_>, advance: &mut dyn FnMut(char) -> f32) -> Layout {
    let mut wrapper =
        Wrapper { rows: Vec::new(), row: Row::default(), used: 0., width: input.width, gap: input.gap };
    match input.lines {
        None => {
            for (word, chars) in input.words.iter().enumerate() {
                wrapper.word(word, chars, advance);
            }
            wrapper.close();
        }
        Some(lines) => {
            for (line, words) in lines.iter().enumerate() {
                wrapper.row.line = line;
                if let Some(&indent) = input.indents.get(line).filter(|&&w| w > 0.) {
                    // Its right margin takes back the gap after it.
                    wrapper.row.indent = true;
                    wrapper.used = indent - input.gap;
                }
                for &word in words {
                    if let Some(chars) = input.words.get(word) {
                        wrapper.word(word, chars, advance);
                    }
                }
                if let Some(glyph) = input.line_end.filter(|_| line + 1 < lines.len()) {
                    if wrapper.used + input.gap + glyph > input.width {
                        wrapper.close();
                    }
                    wrapper.row.line_end = true;
                }
                wrapper.close();
            }
        }
    }
    let mut rows = wrapper.rows;
    let lines = match input.lines {
        Some(lines) => lines.to_vec(),
        None => {
            // Each row of the flow is a line, a broken word's rows together.
            let mut lines: Vec<Vec<usize>> = Vec::new();
            for row in &mut rows {
                let words: Vec<usize> = row.pieces.iter().map(|p| p.word).collect();
                if lines.last().is_none_or(|last| last.last() != words.first()) {
                    lines.push(words);
                }
                row.line = lines.len() - 1;
            }
            lines
        }
    };
    let mut line_rows = vec![rows.len(); lines.len() + 1];
    for (at, row) in rows.iter().enumerate().rev() {
        if let Some(first) = line_rows.get_mut(row.line) {
            *first = at;
        }
    }
    Layout { lines, rows, line_rows }
}

/// The rows the reading window holds and the first one shown, for rows
/// `row_height` high: the window holds the first `display_lines` lines, at
/// least `min_height`, and keeps the line before the current one at its top
/// while the current one fits below it.
pub fn window_rows(
    layout: &Layout,
    current_line: usize,
    display_lines: usize,
    row_height: f32,
    min_height: f32,
) -> (f32, usize) {
    let shown = display_lines.min(layout.lines.len()).saturating_sub(1);
    let bottom = layout.rows_of(shown).end as f32 * row_height;
    let height = bottom.max(min_height);
    let fit = ((height / row_height) as usize).max(1);
    let current = current_line.min(layout.lines.len().saturating_sub(1));
    let mut top = layout.rows_of(current.saturating_sub(1)).start;
    if layout.rows_of(current).end.saturating_sub(top) > fit {
        top = layout.rows_of(current).start;
    }
    (height, top.min(layout.rows.len().saturating_sub(fit)))
}

impl Layout {
    /// The rows of a line.
    pub fn rows_of(&self, line: usize) -> Range<usize> {
        let start = self.line_rows.get(line).copied().unwrap_or(self.rows.len());
        start..self.line_rows.get(line + 1).copied().unwrap_or(self.rows.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<Vec<char>> {
        text.split(' ').map(|w| w.chars().collect()).collect()
    }

    fn lay(words: &[Vec<char>], lines: Option<&[Vec<usize>]>, width: f32) -> Layout {
        let input = LayoutInput { words, lines, indents: &[20.], line_end: Some(10.), width, gap: 5. };
        layout(&input, &mut |_| 10.)
    }

    fn pieces(row: &Row) -> Vec<(usize, usize, usize)> {
        row.pieces.iter().map(|p| (p.word, p.from, p.to)).collect()
    }

    #[test]
    fn words_wrap_as_a_flow_and_each_row_is_a_line() {
        let words = words("ab cd ef g");
        let layout = lay(&words, None, 45.);
        // 20 + 5 + 20 = 45 fits.
        assert_eq!(layout.lines, [vec![0, 1], vec![2, 3]]);
        assert_eq!(layout.line_rows, [0, 1, 2]);
    }

    #[test]
    fn a_word_wider_than_a_row_breaks_and_stays_one_line() {
        let words = words("a bcdefgh i");
        let layout = lay(&words, None, 30.);
        assert_eq!(layout.lines, [vec![0], vec![1], vec![2]]);
        let broken: Vec<_> = layout.rows_of(1).map(|at| pieces(&layout.rows[at])).collect();
        assert_eq!(broken, [vec![(1, 0, 3)], vec![(1, 3, 6)], vec![(1, 6, 7)]]);
    }

    #[test]
    fn the_window_keeps_the_line_before_the_current_one_at_its_top() {
        let words = words("aa bb cc dd ee ff");
        let layout = lay(&words, None, 20.);
        assert_eq!(layout.rows.len(), 6);
        let top = |current| window_rows(&layout, current, 3, 10., 30.).1;
        assert_eq!([top(0), top(1), top(2), top(3)], [0, 0, 1, 2]);
        // The last rows do not scroll past the end.
        assert_eq!(top(5), 3);
        assert_eq!(window_rows(&layout, 0, 3, 10., 45.).0, 45.);
    }

    #[test]
    fn a_line_of_many_rows_makes_the_window_taller() {
        let words = words("a bcdefghijklmnop q");
        let layout = lay(&words, None, 30.);
        // Lines: "a", the broken word in 5 rows, "q".
        assert_eq!(window_rows(&layout, 1, 2, 10., 30.), (60., 0));
        // With fewer lines shown the current one comes to the top.
        assert_eq!(window_rows(&layout, 1, 1, 10., 10.), (10., 1));
    }

    #[test]
    fn the_lines_of_a_text_wrap_inside_themselves() {
        let words = words("ab cd ef");
        let lines = [vec![0, 1], vec![2]];
        let layout = lay(&words, Some(&lines), 40.);
        assert_eq!(layout.lines, lines);
        let rows: Vec<_> = layout.rows.iter().map(|r| (r.line, pieces(r), r.indent, r.line_end)).collect();
        // The indent takes 20 of the first row, so "cd" goes to the next.
        assert_eq!(rows[0], (0, vec![(0, 0, 2)], true, false));
        assert_eq!(rows[1], (0, vec![(1, 0, 2)], false, true));
        assert_eq!(rows.last(), Some(&(1, vec![(2, 0, 2)], false, false)));
        assert_eq!(layout.line_rows.last(), Some(&layout.rows.len()));
        // A glyph that does not fit beside the last word takes a row.
        let narrow = lay(&words, Some(&lines), 30.);
        let ends: Vec<_> = narrow.rows.iter().map(|r| (r.line, r.pieces.len(), r.line_end)).collect();
        assert_eq!(ends, [(0, 0, false), (0, 1, false), (0, 1, false), (0, 0, true), (1, 1, false)]);
    }
}
