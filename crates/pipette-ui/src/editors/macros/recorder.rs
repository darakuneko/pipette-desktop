// SPDX-License-Identifier: GPL-2.0-or-later
//! What the macro recorder makes of key presses. The keys are written in the
//! order pressed: a short press is a tap, or text for a key that types a
//! character; a longer one is a press and a release. A key is written as down
//! … up around later keys only when one is pressed while it is held and it is
//! a modifier or has been held longer than a tap.

use std::borrow::Cow;
use std::time::{Duration, Instant};

use pipette_js_json::JsString;
use pipette_keyboard_data::MacroAction;
use pipette_keycodes::KeycodeTable;

/// The longest press that is a tap.
const TAP: Duration = Duration::from_millis(200);

/// The modifiers, which are held around the keys pressed while they are.
const MODIFIERS: [&str; 8] =
    ["KC_LCTRL", "KC_RCTRL", "KC_LSHIFT", "KC_RSHIFT", "KC_LALT", "KC_RALT", "KC_LGUI", "KC_RGUI"];

/// The `KeyboardEvent.key` name of the key `key` that typed `key_char`, which
/// the keycodes' recorder names are matched against.
pub fn key_name(key: &str, key_char: Option<&str>) -> String {
    if let Some(typed) = key_char {
        let mut chars = typed.chars();
        if let (Some(c), None) = (chars.next(), chars.next())
            && !c.is_control()
        {
            return typed.to_owned();
        }
    }
    let name = match key {
        "space" => " ",
        "up" => "ArrowUp",
        "down" => "ArrowDown",
        "left" => "ArrowLeft",
        "right" => "ArrowRight",
        "platform" => "Meta",
        "scroll_lock" => "ScrollLock",
        other => other,
    };
    name.to_owned()
}

/// The recorder name of a `KeyboardEvent.key` name, in lower case.
fn alias(name: &str) -> &str {
    match name {
        " " => "space",
        "arrowup" => "up",
        "arrowdown" => "down",
        "arrowleft" => "left",
        "arrowright" => "right",
        "control" => "ctrl",
        "escape" => "esc",
        "pageup" => "page up",
        "pagedown" => "page down",
        "capslock" => "caps lock",
        "numlock" => "num lock",
        "scrolllock" => "scroll lock",
        "contextmenu" => "menu",
        "meta" | "super" => "windows",
        other => other,
    }
}

/// Whether `id` is that of a key that types a symbol or a digit, which Shift
/// renames.
fn is_symbol(id: &str) -> bool {
    let mut chars = id.chars();
    matches!((chars.next(), chars.next()), (Some(c), None) if !c.is_alphabetic() && !c.is_whitespace())
}

struct Press {
    /// The `KeyboardEvent.key` name of the key, in lower case.
    name: String,
    down: Instant,
    /// Unset while the key is held.
    up: Option<Instant>,
}

/// A key the recorder knows, as its press is written.
struct Known {
    qmk_id: Cow<'static, str>,
    code: i64,
    printable: Option<&'static str>,
}

impl Known {
    fn is_modifier(&self) -> bool {
        MODIFIERS.contains(&self.qmk_id.as_ref())
    }
}

impl Press {
    fn known(&self, table: &KeycodeTable) -> Option<Known> {
        let keycode = table.find_by_recorder_alias(alias(&self.name))?;
        Some(Known {
            qmk_id: keycode.qmk_id.clone(),
            code: table.deserialize(&keycode.qmk_id),
            printable: keycode.printable,
        })
    }
}

/// One recording.
#[derive(Default)]
pub struct Recorder {
    presses: Vec<Press>,
    /// Each press going down and up, in the order reported.
    edges: Vec<(usize, bool)>,
    /// The keys held now, by physical key, the last pressed last.
    held: Vec<(String, usize)>,
}

impl Recorder {
    /// The key `key`, named `name`, went down. A repeat changes nothing.
    pub fn down(&mut self, key: &str, name: String, now: Instant) {
        if self.held.iter().any(|(held, _)| held == key) {
            return;
        }
        let press = self.presses.len();
        self.presses.push(Press { name: name.to_lowercase(), down: now, up: None });
        self.edges.push((press, false));
        self.held.push((key.to_owned(), press));
    }

    pub fn up(&mut self, key: &str, table: &KeycodeTable, now: Instant) {
        let Some(at) = self.held_as(key) else { return };
        let press = self.held[at].1;
        // macOS does not report the release of a key while Command is held.
        if self.presses[press].known(table).is_some_and(|known| known.qmk_id == "KC_LGUI") {
            self.release_where(now, |other| other.known(table).is_some_and(|known| !known.is_modifier()));
        }
        if let Some(at) = self.held.iter().position(|&(_, held)| held == press) {
            self.release(at, now);
        }
    }

    /// Where the key released as `key` is held. A symbol key is named by what
    /// it types, so one released after Shift changed is the only symbol held.
    fn held_as(&self, key: &str) -> Option<usize> {
        if let Some(at) = self.held.iter().position(|(held, _)| held == key) {
            return Some(at);
        }
        let mut symbols = self.held.iter().enumerate().filter(|(_, (held, _))| is_symbol(held));
        match (is_symbol(key), symbols.next(), symbols.next()) {
            (true, Some((at, _)), None) => Some(at),
            _ => None,
        }
    }

    fn release(&mut self, at: usize, now: Instant) {
        let (_, press) = self.held.remove(at);
        self.presses[press].up = Some(now);
        self.edges.push((press, true));
    }

    /// Closes the held keys `which` takes, the last pressed first.
    fn release_where(&mut self, now: Instant, which: impl Fn(&Press) -> bool) {
        for at in (0..self.held.len()).rev() {
            if which(&self.presses[self.held[at].1]) {
                self.release(at, now);
            }
        }
    }

    /// Closes every key still held: keys released in another window are not
    /// reported here.
    pub fn release_all(&mut self, now: Instant) {
        self.release_where(now, |_| true);
    }

    /// Ends the recording; a key still held counts as released now.
    pub fn finish(mut self, table: &KeycodeTable, now: Instant) -> Vec<MacroAction> {
        self.release_all(now);
        let known: Vec<Option<Known>> = self.presses.iter().map(|press| press.known(table)).collect();
        let modifier = |press: usize| known[press].as_ref().is_some_and(Known::is_modifier);

        let mut held: Vec<usize> = Vec::new();
        let mut around = vec![false; self.presses.len()];
        let mut rolled_over = vec![false; self.presses.len()];
        for &(press, up) in self.edges.iter().filter(|(press, _)| known[*press].is_some()) {
            if up {
                held.retain(|&other| other != press);
                continue;
            }
            for &earlier in &held {
                rolled_over[earlier] = true;
                let since = self.presses[press].down.saturating_duration_since(self.presses[earlier].down);
                if modifier(earlier) || since > TAP {
                    around[earlier] = true;
                }
            }
            held.push(press);
        }

        let mut actions: Vec<MacroAction> = Vec::new();
        // The modifiers other than Shift held around what is being written: a
        // key pressed with one is a key of a shortcut, not a character.
        let mut shortcut_modifiers = 0_usize;
        for &(press, up) in &self.edges {
            let Some(key) = &known[press] else { continue };
            let code = key.code;
            if around[press] {
                actions.push(if up { MacroAction::Up(vec![code]) } else { MacroAction::Down(vec![code]) });
                if modifier(press) && !key.qmk_id.ends_with("SHIFT") {
                    shortcut_modifiers =
                        if up { shortcut_modifiers.saturating_sub(1) } else { shortcut_modifiers + 1 };
                }
                continue;
            }
            if up {
                continue;
            }
            let Press { down, up: released, .. } = &self.presses[press];
            let long = released.is_some_and(|at| at.saturating_duration_since(*down) > TAP);
            let printable = key.printable.filter(|typed| typed.encode_utf16().count() == 1);
            if !rolled_over[press] && long {
                actions.push(MacroAction::Down(vec![code]));
                actions.push(MacroAction::Up(vec![code]));
            } else if let Some(typed) = printable.filter(|_| shortcut_modifiers == 0) {
                // Characters typed one after another are one text.
                if let Some(MacroAction::Text(text)) = actions.last_mut() {
                    let mut units = text.utf16_units();
                    units.extend(typed.encode_utf16());
                    *text = JsString::from_utf16(units);
                } else {
                    actions.push(MacroAction::Text(typed.into()));
                }
            } else {
                actions.push(MacroAction::Tap(vec![code]));
            }
        }
        actions
    }
}
