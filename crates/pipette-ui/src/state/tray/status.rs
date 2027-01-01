// SPDX-License-Identifier: GPL-2.0-or-later
//! What the tray shows of the connected keyboard and the recording: the
//! tooltip, the menu rows and the number format.

/// The menu item ids of the rows that change with the status, and of the
/// two items that act.
pub const SHOW: &str = "show";
pub const QUIT: &str = "quit";
pub const KEYBOARD: &str = "keyboard";
pub const RECORDING: &str = "recording";
pub const COUNT: &str = "count";
pub const KPM: &str = "kpm";

/// The connected keyboard's name and the REC counters.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TrayStatus {
    pub keyboard_name: Option<String>,
    pub recording: bool,
    pub count: f64,
    pub kpm: f64,
}

impl TrayStatus {
    /// The keyboard name the tray shows: none for an empty one too.
    fn shown_name(&self) -> Option<&str> {
        self.keyboard_name.as_deref().filter(|name| !name.is_empty())
    }

    /// The tray icon's tooltip.
    pub fn tooltip(&self) -> String {
        match self.shown_name() {
            None => "Pipette".to_owned(),
            Some(name) if !self.recording => format!("Pipette — {name}"),
            Some(name) => {
                format!(
                    "Pipette — {name} — Cnt: {} · KPM: {}",
                    format_count(self.count),
                    format_count(self.kpm)
                )
            }
        }
    }

    pub fn count_label(&self) -> String {
        format!("Cnt: {}", format_count(self.count))
    }

    pub fn kpm_label(&self) -> String {
        format!("KPM: {}", format_count(self.kpm))
    }

    /// The tray menu: Show, a separator, the disabled info rows and a
    /// separator after them when there are any, then Quit. The labels are
    /// fixed English.
    pub fn menu_rows(&self) -> Vec<MenuRow> {
        let mut rows = vec![MenuRow::item(SHOW, "Show", true), MenuRow::separator()];
        let mut info = Vec::new();
        if let Some(name) = self.shown_name() {
            info.push(MenuRow::item(KEYBOARD, name, false));
        }
        if self.recording {
            info.push(MenuRow::item(RECORDING, "Recording", false));
            info.push(MenuRow::item(COUNT, &self.count_label(), false));
            info.push(MenuRow::item(KPM, &self.kpm_label(), false));
        }
        if !info.is_empty() {
            rows.extend(info);
            rows.push(MenuRow::separator());
        }
        rows.push(MenuRow::item(QUIT, "Quit", true));
        rows
    }
}

/// A tray menu row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuRow {
    pub id: String,
    pub label: String,
    pub enabled: bool,
    pub kind: RowKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    Normal,
    Separator,
}

impl MenuRow {
    fn item(id: &str, label: &str, enabled: bool) -> Self {
        Self { id: id.to_owned(), label: label.to_owned(), enabled, kind: RowKind::Normal }
    }

    /// A separator of the template; the live menu gives its separators ids
    /// of their own.
    fn separator() -> Self {
        Self { id: "separator".to_owned(), label: String::new(), enabled: true, kind: RowKind::Separator }
    }
}

/// `n` as JavaScript's `toLocaleString('en-US')` writes it, as the recorded
/// tray texts have it: the shortest decimal that reads back as `n`
/// (JavaScript's `String(n)` digits, never in exponent form) rounded to three
/// fractional digits, half away from zero, without trailing zeros, the
/// integer part grouped by threes with commas. A negative number keeps its
/// sign even when it rounds to zero (`-0`). Only finite numbers reach this:
/// JSON carries no other.
pub fn format_count(n: f64) -> String {
    // Rust prints a float as its shortest round-trip decimal, in full.
    let digits = format!("{}", n.abs());
    let (int, frac) = digits.split_once('.').unwrap_or((&digits, ""));
    let mut int: Vec<u8> = int.bytes().map(|b| b - b'0').collect();
    let mut frac: Vec<u8> = frac.bytes().map(|b| b - b'0').collect();
    let round_up = frac.get(3).is_some_and(|&digit| digit >= 5);
    frac.truncate(3);
    if round_up && !increment(&mut frac) && !increment(&mut int) {
        int.insert(0, 1);
    }
    while frac.last() == Some(&0) {
        frac.pop();
    }

    let mut out = String::new();
    if n.is_sign_negative() {
        out.push('-');
    }
    for (i, digit) in int.iter().enumerate() {
        if i > 0 && (int.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(char::from(b'0' + digit));
    }
    if !frac.is_empty() {
        out.push('.');
        out.extend(frac.iter().map(|digit| char::from(b'0' + digit)));
    }
    out
}

/// Adds one to the last digit of `digits`, carrying; false when it carries
/// out of the first digit (every digit was 9, now 0).
fn increment(digits: &mut [u8]) -> bool {
    for digit in digits.iter_mut().rev() {
        if *digit == 9 {
            *digit = 0;
        } else {
            *digit += 1;
            return true;
        }
    }
    false
}

/// The longest start of `text` that is at most `max` UTF-16 units, ending
/// on a character boundary.
pub fn truncate_utf16(text: &str, max: usize) -> &str {
    let mut units = 0;
    for (index, ch) in text.char_indices() {
        units += ch.len_utf16();
        if units > max {
            return &text[..index];
        }
    }
    text
}

#[cfg(test)]
#[path = "status_tests.rs"]
mod tests;
