// SPDX-License-Identifier: GPL-2.0-or-later
//! The reading window: the words of the run laid out once, and the rows in
//! view drawn from the run's state.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::{
    App, Bounds, ElementInputHandler, Entity, FocusHandle, Font, Hsla, IntoElement, PaintQuad, Pixels, Point,
    SharedString, Styled as _, TextAlign, TextRun, UnderlineStyle, Window, canvas, fill, point, px, size,
};
use pipette_typing_test::run_state::{RunStatus, TypingTestState};
use pipette_typing_test::view_model::group_into_lines;

use super::layout::{Layout, LayoutInput, Row, layout};
use super::ports::{SharedHost, lock};
use super::screen::TypingScreen;
use crate::theme::{ActivePalette as _, Palette, color::with_alpha};

/// The mark of a line end.
const LINE_END: char = '⏎';

/// Widths of single characters in one font and size.
#[derive(Default)]
pub(super) struct Advances {
    font: Option<(Font, Pixels)>,
    widths: HashMap<char, f32>,
}

impl Advances {
    fn use_font(&mut self, font: Font, font_size: Pixels) {
        if self.font.as_ref().is_none_or(|(f, s)| *f != font || *s != font_size) {
            self.font = Some((font, font_size));
            self.widths.clear();
        }
    }

    pub(super) fn width(&mut self, c: char, window: &Window) -> f32 {
        let Some((font, font_size)) = &self.font else { return 0. };
        *self.widths.entry(c).or_insert_with(|| {
            let run = run(c.len_utf8(), font.clone(), Hsla::default(), None);
            window.text_system().shape_line(c.to_string().into(), *font_size, &[run], None).width.as_f32()
        })
    }
}

fn run(len: usize, font: Font, color: Hsla, underline: Option<UnderlineStyle>) -> TextRun {
    TextRun { len, font, color, background_color: None, underline, strikethrough: None }
}

/// What a layout was made for: a key press changes none of it, but typing
/// past the end of a word.
#[derive(PartialEq, Clone)]
struct Key {
    run_id: String,
    word_count: usize,
    width: f32,
    font_size: f32,
    line_end: bool,
    /// The current word and what was typed past its end.
    extra: Option<(usize, Vec<char>)>,
}

/// The layout of the reading window, kept until the words or the sizes
/// change.
#[derive(Default)]
pub(super) struct LayoutCache {
    key: Option<Key>,
    words: Vec<Vec<char>>,
    /// The run and word count `words` was made for.
    words_of: (String, usize),
    pub(super) advances: Advances,
    pub(super) layout: Rc<Layout>,
    indents: Vec<f32>,
    /// How many layouts were made, for tests.
    pub(super) built: usize,
}

/// The sizes a layout is made for, in window pixels.
pub(super) struct Sizes {
    pub font: Font,
    pub font_size: Pixels,
    pub width: f32,
    pub gap: f32,
}

/// What is typed of the current word, and what is being composed; keys judged
/// by a romaji or kana guide show the kana it has taken.
pub(super) fn typed_and_composed(
    state: &TypingTestState,
    kana_completed: Option<usize>,
    word: &[char],
) -> (Vec<char>, Vec<char>) {
    match kana_completed {
        Some(done) => (word.iter().take(done).copied().collect(), Vec::new()),
        None => (
            state.current_input.to_string_lossy().chars().collect(),
            state.composition_text.to_string_lossy().chars().collect(),
        ),
    }
}

/// What shows past the end of the current word: composed text, then extra
/// typing.
fn past_end(word_len: usize, typed: &[char], composed: &[char]) -> Vec<char> {
    let composed = composed.get(word_len.saturating_sub(typed.len())..).unwrap_or_default();
    composed.iter().chain(typed.get(word_len..).unwrap_or_default()).copied().collect()
}

impl LayoutCache {
    pub(super) fn update(
        &mut self,
        state: &TypingTestState,
        kana_completed: Option<usize>,
        line_end: bool,
        sizes: Sizes,
        window: &Window,
    ) {
        let Sizes { font, font_size, width, gap } = sizes;
        self.advances.use_font(font, font_size);
        if self.words_of.0 != state.run_id || self.words_of.1 != state.words.len() {
            self.words = state.words.iter().map(|w| w.to_string_lossy().chars().collect()).collect();
            self.words_of = (state.run_id.clone(), state.words.len());
            self.key = None;
        }
        let current = state.current_word_index;
        let extra = self.words.get(current).and_then(|word| {
            let (typed, composed) = typed_and_composed(state, kana_completed, word);
            let past = past_end(word.len(), &typed, &composed);
            (!past.is_empty()).then_some((current, past))
        });
        let key = Key {
            run_id: state.run_id.clone(),
            word_count: state.words.len(),
            width,
            font_size: font_size.as_f32(),
            line_end,
            extra,
        };
        if self.key.as_ref() == Some(&key) {
            return;
        }
        let advances = &mut self.advances;
        let lines =
            (!state.line_breaks.is_empty()).then(|| group_into_lines(state.words.len(), &state.line_breaks));
        self.indents = state
            .line_indents
            .iter()
            .map(|indent| indent.to_string_lossy().chars().map(|c| advances.width(c, window)).sum())
            .collect();
        let line_end = (key.line_end && lines.is_some()).then(|| advances.width(LINE_END, window));
        // The current word is laid out with what shows past its end.
        let plain = key.extra.as_ref().map(|(at, past)| {
            let word = &mut self.words[*at];
            let plain = word.len();
            word.extend(past);
            (*at, plain)
        });
        let input = LayoutInput {
            words: &self.words,
            lines: lines.as_deref(),
            indents: &self.indents,
            line_end,
            width,
            gap,
        };
        self.layout = Rc::new(layout(&input, &mut |c| advances.width(c, window)));
        if let Some((at, len)) = plain {
            self.words[at].truncate(len);
        }
        self.key = Some(key);
        self.built += 1;
    }
}

/// How one character is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Look {
    Muted,
    Correct,
    Wrong,
    Composed,
}

/// The characters of a word as they show, by where it stands: typed, being
/// typed, or to come.
pub(super) fn looks(
    state: &TypingTestState,
    kana_completed: Option<usize>,
    index: usize,
    word: &[char],
) -> Vec<(char, Look)> {
    let current = state.current_word_index;
    if index > current {
        return word.iter().map(|&c| (c, Look::Muted)).collect();
    }
    let judged = |typed: &[char], at: usize, c: char| match typed.get(at) {
        Some(&t) if t == c => (c, Look::Correct),
        Some(&t) => (t, Look::Wrong),
        None => (c, Look::Muted),
    };
    if index < current {
        let Some(result) = state.word_results.get(index) else { return Vec::new() };
        if result.correct {
            return word.iter().map(|&c| (c, Look::Correct)).collect();
        }
        let typed: Vec<char> = result.typed.to_string_lossy().chars().collect();
        return word.iter().enumerate().map(|(at, &c)| judged(&typed, at, c)).collect();
    }
    let (typed, composed) = typed_and_composed(state, kana_completed, word);
    let mut out: Vec<(char, Look)> = word
        .iter()
        .enumerate()
        .map(|(at, &c)| match at.checked_sub(typed.len()).and_then(|i| composed.get(i)) {
            Some(&composing) => (composing, Look::Composed),
            None => judged(&typed, at, c),
        })
        .collect();
    let past = composed.get(word.len().saturating_sub(typed.len())..).unwrap_or_default();
    out.extend(past.iter().map(|&c| (c, Look::Composed)));
    out.extend(typed.get(word.len()..).unwrap_or_default().iter().map(|&c| (c, Look::Wrong)));
    out
}

/// Everything a paint of the reading window reads besides the run itself.
pub(super) struct WordsElement {
    pub host: SharedHost,
    pub layout: Rc<Layout>,
    pub cache: Rc<RefCell<LayoutCache>>,
    pub screen: Entity<TypingScreen>,
    pub focus: FocusHandle,
    pub kana_completed: Option<usize>,
    pub font: Font,
    pub font_size: Pixels,
    pub row_height: Pixels,
    pub gap: Pixels,
    pub first_row: usize,
    pub rows: usize,
    pub caret_visible: bool,
    pub caret: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// Pixels per design pixel.
    pub zoom: f32,
}

impl WordsElement {
    pub(super) fn element(self) -> impl IntoElement {
        canvas(
            |_, _, _| {},
            move |bounds, (), window, cx| {
                let handler = ElementInputHandler::new(bounds, self.screen.clone());
                window.handle_input(&self.focus, handler, cx);
                self.paint(bounds, window, cx);
            },
        )
        .size_full()
    }

    fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let palette = cx.palette();
        let host = lock(&self.host);
        let state = host.state();
        let mut cache = self.cache.borrow_mut();
        let cache = &mut *cache;
        let bottom = window.viewport_size().height;
        self.caret.set(None);
        for (at, row) in self.layout.rows.iter().skip(self.first_row).take(self.rows).enumerate() {
            let top = bounds.top() + self.row_height * at as f32;
            if top > bottom {
                break;
            }
            self.paint_row(point(bounds.left(), top), row, state, cache, palette, window, cx);
        }
    }

    #[expect(clippy::too_many_arguments, reason = "one paint pass shares them")]
    fn paint_row(
        &self,
        origin: Point<Pixels>,
        row: &Row,
        state: &TypingTestState,
        cache: &mut LayoutCache,
        palette: Palette,
        window: &mut Window,
        cx: &mut App,
    ) {
        let faint = with_alpha(palette.content_muted, 0.4);
        let mut x = origin.x;
        if row.indent {
            if let Some(indent) = state.line_indents.get(row.line) {
                let text = SharedString::from(indent.to_string_lossy());
                let run = run(text.len(), self.font.clone(), faint.into(), None);
                self.paint_text(text, &[run], point(x, origin.y), window, cx);
            }
            x += px(cache.indents.get(row.line).copied().unwrap_or(0.));
        }
        for piece in &row.pieces {
            let Some(word) = cache.words.get(piece.word) else { continue };
            let shown = looks(state, self.kana_completed, piece.word, word);
            // A piece ending the word takes what shows past its end.
            let to = if piece.to >= word.len() { shown.len() } else { piece.to };
            let part = shown.get(piece.from..to).unwrap_or_default();
            let (text, runs) = self.shape(part, palette);
            let line = self.paint_text(text, &runs, point(x, origin.y), window, cx);
            if piece.word == state.current_word_index && state.status != RunStatus::Finished {
                let (typed, _) = typed_and_composed(state, self.kana_completed, word);
                // The caret stands before the next character to type, or
                // after what shows past the word.
                let at = if typed.len() < word.len() { typed.len() } else { shown.len() };
                let last = to == shown.len();
                if at >= piece.from && (at < to || last && at == to) {
                    let index: usize = part.iter().take(at - piece.from).map(|(c, _)| c.len_utf8()).sum();
                    self.paint_caret(point(x + line.x_for_index(index), origin.y), palette, window);
                }
            }
            x += line.width + self.gap;
        }
        if row.line_end {
            let text = SharedString::from(LINE_END.to_string());
            let run = run(text.len(), self.font.clone(), faint.into(), None);
            self.paint_text(text, &[run], point(x, origin.y), window, cx);
        }
    }

    /// The text of a part of a word and the runs that colour it.
    fn shape(&self, part: &[(char, Look)], palette: Palette) -> (SharedString, Vec<TextRun>) {
        let underline = |color: Hsla, thickness: f32| {
            Some(UnderlineStyle { thickness: px(thickness * self.zoom), color: Some(color), wavy: false })
        };
        let mut text = String::new();
        let mut runs: Vec<TextRun> = Vec::new();
        let mut last = None;
        for &(c, look) in part {
            text.push(c);
            if last == Some(look) {
                if let Some(run) = runs.last_mut() {
                    run.len += c.len_utf8();
                }
                continue;
            }
            last = Some(look);
            let (color, line) = match look {
                Look::Muted => (palette.content_muted, None),
                Look::Correct => (palette.success, None),
                Look::Wrong => (palette.danger, underline(with_alpha(palette.danger, 0.5).into(), 2.)),
                Look::Composed => {
                    (with_alpha(palette.accent, 0.6), underline(with_alpha(palette.accent, 0.3).into(), 1.))
                }
            };
            runs.push(run(c.len_utf8(), self.font.clone(), color.into(), line));
        }
        (text.into(), runs)
    }

    fn paint_text(
        &self,
        text: SharedString,
        runs: &[TextRun],
        origin: Point<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> gpui_kit::ShapedLine {
        let line = window.text_system().shape_line(text, self.font_size, runs, None);
        if let Err(err) = line.paint(origin, self.row_height, TextAlign::Left, None, window, cx) {
            log::warn!("[typing-test] a word could not be drawn: {err}");
        }
        line
    }

    fn paint_caret(&self, origin: Point<Pixels>, palette: Palette, window: &mut Window) {
        let height = self.font_size * 1.1;
        let top = origin.y + (self.row_height - height) / 2.;
        let bounds = Bounds::new(point(origin.x, top), size(px(2. * self.zoom), height));
        self.caret.set(Some(bounds));
        if self.caret_visible {
            let quad: PaintQuad = fill(bounds, palette.accent).corner_radii(px(self.zoom));
            window.paint_quad(quad);
        }
    }
}

#[cfg(test)]
mod tests {
    use pipette_typing_test::run_state::{TypingTestState, WordResult};
    use pipette_typing_test::words::supply::WordsForConfig;

    use super::*;

    fn state(words: &[&str]) -> TypingTestState {
        let words =
            WordsForConfig { words: words.iter().map(|&w| w.into()).collect(), ..WordsForConfig::default() };
        TypingTestState::fresh(words, RunStatus::Running, None, "run".into())
    }

    fn shown(state: &TypingTestState, kana: Option<usize>, index: usize, word: &str) -> String {
        looks(state, kana, index, &word.chars().collect::<Vec<_>>())
            .iter()
            .map(|(c, look)| {
                let mark = match look {
                    Look::Muted => '.',
                    Look::Correct => '+',
                    Look::Wrong => '!',
                    Look::Composed => '~',
                };
                format!("{c}{mark}")
            })
            .collect()
    }

    #[test]
    fn a_done_word_shows_what_was_typed_where_it_differs() {
        let mut state = state(&["ab", "cd"]);
        state.current_word_index = 1;
        state.word_results = vec![WordResult { word: "ab".into(), typed: "axz".into(), correct: false }];
        assert_eq!(shown(&state, None, 0, "ab"), "a+x!");
        state.word_results[0].correct = true;
        assert_eq!(shown(&state, None, 0, "ab"), "a+b+");
        assert_eq!(shown(&state, None, 2, "ef"), "e.f.");
    }

    #[test]
    fn the_current_word_shows_typed_composed_and_extra_characters() {
        let mut state = state(&["abc"]);
        state.current_input = "ax".into();
        assert_eq!(shown(&state, None, 0, "abc"), "a+x!c.");
        state.current_input = "abcde".into();
        assert_eq!(shown(&state, None, 0, "abc"), "a+b+c+d!e!");
        state.current_input = "a".into();
        state.composition_text = "xyz".into();
        assert_eq!(shown(&state, None, 0, "abc"), "a+x~y~z~");
        // Under a guide the kana taken is shown and nothing composed.
        assert_eq!(shown(&state, Some(2), 0, "abc"), "a+b+c.");
    }
}
