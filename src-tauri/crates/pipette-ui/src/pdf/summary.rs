// SPDX-License-Identifier: GPL-2.0-or-later
//! The pages of the entries (pdf-summary-pages.ts): tap dances, macros,
//! combos, alt repeat keys and key overrides, as cards.

use pipette_js_json::Value;
use pipette_keyboard_data::MacroAction;

use super::canvas::{Align, Canvas, Font, Style};
use super::keys::{FOOTER_HEIGHT, MARGIN, PAGE_WIDTH, USABLE_WIDTH, sanitize, trim};
use super::sheet::KeymapSheet;

/// A4 landscape.
pub(super) const PAGE_HEIGHT: f64 = 210.;
const CARD_GAP: f64 = 3.;
const CARD_PADDING: f64 = 2.5;
const CARD_CORNER: f64 = 1.5;
const BADGE_CORNER: f64 = 0.8;
const BADGE_PADDING_X: f64 = 1.5;
const BADGE_PADDING_Y: f64 = 0.8;
const BADGE_FONT: f64 = 7.;
/// The badge's text in millimetres with its padding.
const BADGE_HEIGHT: f64 = BADGE_FONT * 0.353 + BADGE_PADDING_Y * 2.;
/// The fill of the badge that names a card.
const NAME_FILL: [u8; 3] = [0x1E, 0x29, 0x3B];
const KEY_FILL: [u8; 3] = [0xF1, 0xF5, 0xF9];
const ROW: f64 = 5.;
const SINGLE_ROW: f64 = 10.;
const SECTION_HEADER: f64 = 8.;

const MOD_NAMES: [(i64, &str); 8] = [
    (1, "LCtrl"),
    (2, "LShift"),
    (4, "LAlt"),
    (8, "LGUI"),
    (16, "RCtrl"),
    (32, "RShift"),
    (64, "RAlt"),
    (128, "RGUI"),
];

fn number(entry: &Value, key: &str) -> i64 {
    match entry.as_object().and_then(|object| object.get(key)) {
        Some(Value::Number(n)) => *n as i64,
        _ => 0,
    }
}

fn enabled(entry: &Value) -> bool {
    entry.as_object().and_then(|object| object.get("enabled")).is_some_and(Value::is_truthy)
}

fn modifiers(mask: i64) -> String {
    let names: Vec<&str> =
        MOD_NAMES.into_iter().filter(|(bit, _)| mask & bit != 0).map(|(_, name)| name).collect();
    names.join("+")
}

/// The first line of a key's label, or its name.
fn key_label(sheet: &KeymapSheet, code: i64) -> String {
    let qmk_id = sheet.table.serialize(code);
    let label = sheet.table.keycode_label(&qmk_id);
    let first = sanitize(label.split('\n').next().unwrap_or_default());
    if !trim(&first).is_empty() {
        return first;
    }
    sanitize(qmk_id.strip_prefix("KC_").unwrap_or(&qmk_id))
}

/// The QMK name a macro's badge shows.
fn macro_label(sheet: &KeymapSheet, code: i64) -> String {
    let qmk_id = sheet.table.serialize(code);
    sanitize(qmk_id.strip_prefix("KC_").unwrap_or(&qmk_id))
}

/// The cards of one section, over as many pages as they need.
struct Grid {
    title: &'static str,
    columns: usize,
    card_height: f64,
    width: f64,
    y: f64,
    column: usize,
}

impl Grid {
    fn new(canvas: &mut Canvas, title: &'static str, columns: usize, card_height: f64) -> Self {
        let width = (USABLE_WIDTH - CARD_GAP * (columns as f64 - 1.)) / columns as f64;
        let mut grid = Self { title, columns, card_height, width, y: 0., column: 0 };
        grid.page(canvas, false);
        grid
    }

    fn page(&mut self, canvas: &mut Canvas, continued: bool) {
        canvas.add_page(PAGE_WIDTH, PAGE_HEIGHT);
        canvas.set_font(Font::Bold);
        canvas.set_font_size(12.);
        canvas.set_text_gray(0);
        let title = if continued { format!("{} (cont.)", self.title) } else { self.title.to_owned() };
        canvas.text(&title, MARGIN, MARGIN + 5., Align::Left, false);
        self.y = MARGIN + SECTION_HEADER;
        self.column = 0;
    }

    /// Moves to the next card and gives its left edge.
    fn next(&mut self, canvas: &mut Canvas) -> f64 {
        if self.column >= self.columns {
            self.y += self.card_height + CARD_GAP;
            self.column = 0;
        }
        if self.y + self.card_height > PAGE_HEIGHT - MARGIN - FOOTER_HEIGHT {
            self.page(canvas, true);
        }
        let x = MARGIN + self.column as f64 * (self.width + CARD_GAP);
        self.column += 1;
        x
    }

    fn card(&self, canvas: &mut Canvas, x: f64, enabled: bool) {
        canvas.set_fill_gray(if enabled { 255 } else { 245 });
        canvas.set_draw_gray(200);
        canvas.set_line_width(0.2);
        canvas.rounded_rect(x, self.y, self.width, self.card_height, CARD_CORNER, Style::FillStroke);
    }
}

/// A label in a box; gives the box's width.
fn badge(canvas: &mut Canvas, label: &str, x: f64, y: f64, fill: [u8; 3], text: [u8; 3]) -> f64 {
    canvas.set_font_size(BADGE_FONT);
    let width = canvas.text_width(label) + BADGE_PADDING_X * 2.;
    canvas.set_fill_color(fill);
    canvas.set_draw_gray(200);
    canvas.set_line_width(0.15);
    canvas.rounded_rect(x, y, width, BADGE_HEIGHT, BADGE_CORNER, Style::FillStroke);
    canvas.set_text_color(text);
    canvas.text(label, x + width / 2., y + BADGE_HEIGHT / 2., Align::Center, true);
    width
}

fn key_badge(canvas: &mut Canvas, label: &str, x: f64, y: f64) -> f64 {
    badge(canvas, label, x, y, KEY_FILL, [0; 3])
}

fn name_badge(canvas: &mut Canvas, label: &str, x: f64, y: f64) -> f64 {
    badge(canvas, label, x, y, NAME_FILL, [255; 3])
}

/// Small gray text on the line whose middle is `y`.
fn note(canvas: &mut Canvas, text: &str, x: f64, y: f64, gray: u8) {
    canvas.set_font_size(BADGE_FONT);
    canvas.set_text_gray(gray);
    canvas.text(text, x, y, Align::Left, true);
}

fn arrow(canvas: &mut Canvas, text: &str, x: f64, y: f64) {
    canvas.set_font_size(BADGE_FONT);
    canvas.set_text_gray(150);
    canvas.text(text, x, y, Align::Center, true);
}

/// The entries of `list` that are not empty, with their numbers.
fn configured<'a>(list: &'a [Value], keys: &[&str]) -> Vec<(usize, &'a Value)> {
    let set = |entry: &Value| keys.iter().any(|key| number(entry, key) != 0);
    list.iter().enumerate().filter(|(_, entry)| set(entry)).collect()
}

fn tap_dances(canvas: &mut Canvas, sheet: &KeymapSheet) {
    const KEYS: [&str; 4] = ["onTap", "onHold", "onDoubleTap", "onTapHold"];
    const NAMES: [&str; 4] = ["Tap:", "Hold:", "DblTap:", "TpHold:"];
    let entries = configured(&sheet.tap_dance, &KEYS);
    if entries.is_empty() {
        return;
    }
    let height = ROW * 5. + CARD_PADDING * 2.;
    let mut grid = Grid::new(canvas, "Tap-Hold / Tap Dance", 3, height);
    for (index, entry) in entries {
        let x = grid.next(canvas);
        grid.card(canvas, x, true);
        let header = grid.y + CARD_PADDING;
        name_badge(canvas, &format!("TD{index}"), x + CARD_PADDING, header);
        canvas.set_font(Font::Normal);
        let term = format!("{}ms", number(entry, "tappingTerm"));
        note(canvas, &term, x + CARD_PADDING + 18., header + BADGE_HEIGHT / 2., 120);
        for (row, (name, key)) in NAMES.into_iter().zip(KEYS).enumerate() {
            let y = header + (row as f64 + 1.) * ROW;
            canvas.set_font(Font::Normal);
            note(canvas, name, x + CARD_PADDING, y + ROW / 2., 120);
            let code = number(entry, key);
            if code != 0 {
                let label = key_label(sheet, code);
                key_badge(canvas, &label, x + CARD_PADDING + 18., y + (ROW - BADGE_HEIGHT) / 2.);
            }
        }
    }
}

fn macros(canvas: &mut Canvas, sheet: &KeymapSheet) {
    let entries: Vec<(usize, &Vec<MacroAction>)> =
        sheet.macros.iter().enumerate().filter(|(_, actions)| !actions.is_empty()).collect();
    if entries.is_empty() {
        return;
    }
    let mut grid = Grid::new(canvas, "Macros", 2, SINGLE_ROW);
    for (index, actions) in entries {
        let card = grid.next(canvas);
        grid.card(canvas, card, true);
        canvas.set_font(Font::Normal);
        let y = grid.y + (SINGLE_ROW - BADGE_HEIGHT) / 2.;
        let middle = y + BADGE_HEIGHT / 2.;
        let end = card + grid.width - CARD_PADDING;
        let mut x = card + CARD_PADDING;
        x += name_badge(canvas, &format!("M{index}"), x, y) + 2.;
        for action in actions {
            if x >= end - 5. {
                note(canvas, "...", x, middle, 150);
                break;
            }
            match action {
                MacroAction::Text(text) => {
                    let quoted = format!("\"{}\"", sanitize(&text.to_string_lossy()));
                    canvas.set_font_size(BADGE_FONT);
                    canvas.set_font(Font::Italic);
                    canvas.set_text_gray(80);
                    canvas.text(&quoted, x, middle, Align::Left, true);
                    x += canvas.text_width(&quoted) + 2.;
                    canvas.set_font(Font::Normal);
                }
                MacroAction::Tap(codes) | MacroAction::Down(codes) | MacroAction::Up(codes) => {
                    let prefix = match action {
                        MacroAction::Tap(_) => "Tap:",
                        MacroAction::Down(_) => "Dn:",
                        _ => "Up:",
                    };
                    note(canvas, prefix, x, middle, 120);
                    x += canvas.text_width(prefix) + 0.5;
                    for &code in codes {
                        if x >= end - 5. {
                            break;
                        }
                        let label = macro_label(sheet, code);
                        x += key_badge(canvas, &label, x, y) + 1.;
                    }
                }
                MacroAction::Delay(delay) => {
                    let text = format!("{delay}ms");
                    note(canvas, &text, x, middle, 120);
                    x += canvas.text_width(&text) + 2.;
                }
            }
        }
    }
}

fn combos(canvas: &mut Canvas, sheet: &KeymapSheet) {
    let entries = configured(&sheet.combo, &["key1", "key2", "key3", "key4", "output"]);
    if entries.is_empty() {
        return;
    }
    let mut grid = Grid::new(canvas, "Combos", 2, SINGLE_ROW);
    for (_, entry) in entries {
        let card = grid.next(canvas);
        grid.card(canvas, card, true);
        canvas.set_font(Font::Normal);
        let y = grid.y + (SINGLE_ROW - BADGE_HEIGHT) / 2.;
        let middle = y + BADGE_HEIGHT / 2.;
        let mut x = card + CARD_PADDING;
        let keys = ["key1", "key2", "key3", "key4"].map(|key| number(entry, key));
        for (i, code) in keys.into_iter().filter(|&code| code != 0).enumerate() {
            if i > 0 {
                arrow(canvas, "+", x + 1.5, middle);
                x += 3.;
            }
            let label = key_label(sheet, code);
            x += key_badge(canvas, &label, x, y) + 1.;
        }
        arrow(canvas, "->", x + 1.5, middle);
        x += 5.;
        let label = key_label(sheet, number(entry, "output"));
        key_badge(canvas, &label, x, y);
    }
}

fn alt_repeat_keys(canvas: &mut Canvas, sheet: &KeymapSheet) {
    let entries = configured(&sheet.alt_repeat_key, &["lastKey", "altKey"]);
    if entries.is_empty() {
        return;
    }
    let mut grid = Grid::new(canvas, "Alt Repeat Keys", 2, SINGLE_ROW);
    for (index, entry) in entries {
        let card = grid.next(canvas);
        let on = enabled(entry);
        grid.card(canvas, card, on);
        canvas.set_font(Font::Normal);
        let y = grid.y + (SINGLE_ROW - BADGE_HEIGHT) / 2.;
        let middle = y + BADGE_HEIGHT / 2.;
        let mut x = card + CARD_PADDING;
        x += name_badge(canvas, &format!("AR{index}"), x, y) + 2.;
        let last = number(entry, "lastKey");
        if last != 0 {
            let label = key_label(sheet, last);
            x += key_badge(canvas, &label, x, y) + 1.;
        }
        let mods = modifiers(number(entry, "allowedMods"));
        if !mods.is_empty() {
            let text = format!("+ {mods}");
            note(canvas, &text, x + 1., middle, 150);
            x += canvas.text_width(&text) + 2.;
        }
        arrow(canvas, "->", x + 1.5, middle);
        x += 5.;
        let alt = number(entry, "altKey");
        if alt != 0 {
            let label = key_label(sheet, alt);
            key_badge(canvas, &label, x, y);
        }
        if !on {
            canvas.set_font_size(BADGE_FONT);
            canvas.set_text_gray(180);
            canvas.text("(off)", card + grid.width - CARD_PADDING, middle, Align::Right, true);
        }
    }
}

fn key_overrides(canvas: &mut Canvas, sheet: &KeymapSheet) {
    let entries = configured(&sheet.key_override, &["triggerKey", "replacementKey"]);
    if entries.is_empty() {
        return;
    }
    let height = ROW * 3. + CARD_PADDING * 2.;
    let mut grid = Grid::new(canvas, "Key Overrides", 3, height);
    for (index, entry) in entries {
        let card = grid.next(canvas);
        let on = enabled(entry);
        grid.card(canvas, card, on);
        let header = grid.y + CARD_PADDING;
        name_badge(canvas, &format!("KO{index}"), card + CARD_PADDING, header);
        canvas.set_font(Font::Normal);
        let state = if on { "Enabled" } else { "Disabled" };
        let gray = if on { 100 } else { 180 };
        note(canvas, state, card + CARD_PADDING + 18., header + BADGE_HEIGHT / 2., gray);
        let trigger_y = header + ROW;
        canvas.set_text_gray(120);
        canvas.text("Trigger:", card + CARD_PADDING, trigger_y + ROW / 2., Align::Left, true);
        let mut x = card + CARD_PADDING + 18.;
        let trigger = number(entry, "triggerKey");
        if trigger != 0 {
            let label = key_label(sheet, trigger);
            x += key_badge(canvas, &label, x, trigger_y + (ROW - BADGE_HEIGHT) / 2.) + 1.;
        }
        let mods = modifiers(number(entry, "triggerMods"));
        if !mods.is_empty() {
            note(canvas, &format!("+ {mods}"), x + 1., trigger_y + ROW / 2., 150);
        }
        let output_y = trigger_y + ROW;
        canvas.set_font(Font::Normal);
        note(canvas, "Output:", card + CARD_PADDING, output_y + ROW / 2., 120);
        let output = number(entry, "replacementKey");
        if output != 0 {
            let label = key_label(sheet, output);
            key_badge(canvas, &label, card + CARD_PADDING + 18., output_y + (ROW - BADGE_HEIGHT) / 2.);
        }
    }
}

/// Appends the pages of the entries that are set.
pub(super) fn append(canvas: &mut Canvas, sheet: &KeymapSheet) {
    tap_dances(canvas, sheet);
    macros(canvas, sheet);
    combos(canvas, sheet);
    alt_repeat_keys(canvas, sheet);
    key_overrides(canvas, sheet);
}
