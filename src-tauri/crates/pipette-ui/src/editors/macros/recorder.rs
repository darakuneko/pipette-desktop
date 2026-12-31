// SPDX-License-Identifier: GPL-2.0-or-later
//! What the macro recorder makes of key presses (MacroRecorder.tsx): a short
//! press is a tap, or text for a key that types a character; a longer one is a
//! press and a release.

use std::time::{Duration, Instant};

use pipette_js_json::JsString;
use pipette_keyboard_data::MacroAction;
use pipette_keycodes::KeycodeTable;

/// The longest press that is a tap.
const TAP: Duration = Duration::from_millis(200);

/// The name a browser gives the key `key` that typed `key_char`, which the
/// keycodes' recorder names are matched against.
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
        other => other,
    };
    name.to_owned()
}

struct Held {
    key: String,
    name: String,
    since: Instant,
}

/// One recording.
#[derive(Default)]
pub struct Recorder {
    held: Vec<Held>,
    actions: Vec<MacroAction>,
}

impl Recorder {
    /// The key `key`, named `name`, went down. A repeat changes nothing.
    pub fn down(&mut self, key: &str, name: String, now: Instant) {
        if self.held.iter().all(|held| held.key != key) {
            self.held.push(Held { key: key.to_owned(), name, since: now });
        }
    }

    pub fn up(&mut self, key: &str, table: &KeycodeTable, now: Instant) {
        if let Some(at) = self.held.iter().position(|held| held.key == key) {
            let held = self.held.remove(at);
            self.press(&held, table, now);
        }
    }

    fn press(&mut self, held: &Held, table: &KeycodeTable, now: Instant) {
        let keycode = table.find_by_recorder_alias(&held.name.to_lowercase());
        let code = keycode.map(|keycode| table.deserialize(&keycode.qmk_id));
        if now.saturating_duration_since(held.since) > TAP {
            if let Some(code) = code {
                self.actions.push(MacroAction::Down(vec![code]));
                self.actions.push(MacroAction::Up(vec![code]));
            }
            return;
        }
        let printable =
            keycode.and_then(|keycode| keycode.printable).filter(|typed| typed.encode_utf16().count() == 1);
        if let Some(typed) = printable {
            // Characters typed one after another are one text.
            if let Some(MacroAction::Text(text)) = self.actions.last_mut() {
                let mut units = text.utf16_units();
                units.extend(typed.encode_utf16());
                *text = JsString::from_utf16(units);
            } else {
                self.actions.push(MacroAction::Text(typed.into()));
            }
        } else if let Some(code) = code {
            self.actions.push(MacroAction::Tap(vec![code]));
        }
    }

    /// Ends the recording; a key still held counts as released now.
    pub fn finish(mut self, table: &KeycodeTable, now: Instant) -> Vec<MacroAction> {
        for held in std::mem::take(&mut self.held) {
            self.press(&held, table, now);
        }
        self.actions
    }
}
