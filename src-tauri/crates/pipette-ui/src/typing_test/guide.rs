// SPDX-License-Identifier: GPL-2.0-or-later
//! The romaji and kana guide rows below the reading window
//! (TypingTestGuideRows.tsx).

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    AnyElement, App, Font, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    SharedString, Styled as _, StyledText, TestSupportExt as _, TextRun, div,
};
use pipette_typing_test::kana_input::KanaGuide;
use pipette_typing_test::romaji::input::RomajiGuide;
use pipette_typing_test::view_model::{guide_lines, with_due_word};

use crate::i18n::Translate as _;
use crate::metrics::{LINE_XS, TEXT_XS, space};
use crate::theme::{ActivePalette as _, Palette, color::with_alpha};

/// The most rows of one guide line that are shaped. A line past it is cut: its
/// end is out of sight.
const MAX_ROWS: f32 = 4.;

pub(super) struct Guides {
    pub romaji: Option<RomajiGuide>,
    pub kana: Option<KanaGuide>,
    pub current_word: usize,
    pub ime_detected: bool,
}

/// Text in colours, up to a number of characters. The colours are given to
/// runs: a highlight would blend a faint one into the text colour.
struct Painted {
    text: String,
    /// The bytes of each colour, in order.
    colors: Vec<(usize, Hsla)>,
    left: usize,
}

impl Painted {
    fn new(max_chars: usize) -> Self {
        Self { text: String::new(), colors: Vec::new(), left: max_chars }
    }

    fn push(&mut self, text: &str, color: gpui_kit::Rgba) {
        if self.left == 0 || text.is_empty() {
            return;
        }
        let end = text.char_indices().nth(self.left).map_or(text.len(), |(at, _)| at);
        let text = &text[..end];
        self.left -= text.chars().count();
        self.text.push_str(text);
        let color = Hsla::from(color);
        match self.colors.last_mut() {
            Some((len, last)) if *last == color => *len += text.len(),
            _ => self.colors.push((text.len(), color)),
        }
    }

    fn element(self, font: &Font) -> AnyElement {
        let runs = self
            .colors
            .into_iter()
            .map(|(len, color)| TextRun {
                len,
                font: font.clone(),
                color,
                background_color: None,
                underline: None,
                strikethrough: None,
            })
            .collect();
        StyledText::new(SharedString::from(self.text)).with_runs(runs).into_any_element()
    }
}

/// The romaji spelling of the words of one line, by where each stands.
fn romaji_line(guide: &RomajiGuide, words: &[usize], current: usize, max: usize, p: Palette) -> Painted {
    let mut out = Painted::new(max);
    for (at, &word) in words.iter().enumerate() {
        let space = if at == 0 { "" } else { " " };
        if word == current {
            out.push(space, p.success);
            out.push(&guide.typed.to_string_lossy(), p.success);
            out.push(&guide.remaining.to_string_lossy(), p.content_muted);
            continue;
        }
        let color =
            if word < current { with_alpha(p.success, 0.6) } else { with_alpha(p.content_muted, 0.4) };
        let spelling = guide.words.get(word).map(|w| w.to_string_lossy()).unwrap_or_default();
        out.push(space, color);
        out.push(&spelling, color);
    }
    out
}

/// The kana left of the current word, those needing Shift marked, then the
/// next words.
fn kana_line(guide: &KanaGuide, current: usize, max: usize, p: Palette) -> Painted {
    let mut out = Painted::new(max);
    for unit in guide.remaining() {
        let color = if unit.needs_shift { p.warning } else { p.content_muted };
        out.push(&unit.char.to_string_lossy(), color);
        if out.left == 0 {
            return out;
        }
    }
    let faint = with_alpha(p.content_muted, 0.4);
    let end = current.saturating_add(guide.line_count as usize).min(guide.words.len());
    for units in guide.words.get(current + 1..end).unwrap_or_default() {
        out.push(" ", faint);
        for unit in units {
            out.push(&unit.char.to_string_lossy(), faint);
        }
    }
    out
}

/// The guide rows, `None` while neither guide shows. They start where the
/// reading window of `width` does in a pane of `pane`, and may run past it.
pub(super) fn rows(
    guides: Guides,
    lines: &[Vec<usize>],
    width: Pixels,
    pane: Pixels,
    font_size: Pixels,
    advance: f32,
    cx: &App,
) -> Option<AnyElement> {
    let palette = cx.palette();
    let Guides { romaji, kana, current_word, ime_detected } = guides;
    let left = ((pane - width) / 2.).max(Pixels::ZERO);
    let font = gpui_kit::font(cx.theme().mono_font_family.clone());
    let room = (pane - left).as_f32();
    let max = ((room / advance).ceil() * MAX_ROWS) as usize;
    let (show_row, hint) = match (&romaji, &kana) {
        (Some(guide), _) => (guide.show_row, "editor.typingTest.romaji.imeHint"),
        (None, Some(guide)) => (guide.show_row, "editor.typingTest.kana.imeHint"),
        (None, None) => return None,
    };
    if !show_row && !ime_detected {
        return None;
    }
    let mut painted = Vec::new();
    if show_row {
        if let Some(guide) = &romaji {
            let count = guide.line_count as usize;
            let shown = guide_lines(lines, current_word, count).to_vec();
            for words in with_due_word(shown, current_word, guide.next_word_due) {
                painted.push(romaji_line(guide, &words, current_word, max, palette).element(&font));
            }
        } else if let Some(guide) = &kana {
            painted.push(kana_line(guide, current_word, max, palette).element(&font));
        }
    }
    let element = div()
        .id("typing-guide")
        .test_support()
        .flex()
        .flex_col()
        .items_start()
        .w_full()
        .gap(space(1.))
        .pl(left)
        .text_size(font_size)
        .line_height(font_size * 1.5)
        .children(painted.into_iter().map(|line| div().w_full().child(line)))
        .children(ime_detected.then(|| {
            div()
                .id("typing-ime-hint")
                .test_support()
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .text_color(palette.warning)
                .child(cx.t(hint))
        }));
    Some(element.into_any_element())
}
