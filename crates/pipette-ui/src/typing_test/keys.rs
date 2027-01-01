// SPDX-License-Identifier: GPL-2.0-or-later
//! A GPUI key press as the typing test takes it: what `KeyboardEvent` calls
//! `key`, `code`, the modifiers and `repeat`.

use std::collections::HashSet;

use gpui_kit::{Keystroke, Modifiers};
use pipette_typing_test::key::{KeyEvent, PhysicalKey};

/// The keys with names, as `KeyboardEvent.key` names them.
const NAMED: [(&str, &str); 14] = [
    ("enter", "Enter"),
    ("backspace", "Backspace"),
    ("tab", "Tab"),
    ("escape", "Escape"),
    ("delete", "Delete"),
    ("insert", "Insert"),
    ("home", "Home"),
    ("end", "End"),
    ("pageup", "PageUp"),
    ("pagedown", "PageDown"),
    ("up", "ArrowUp"),
    ("down", "ArrowDown"),
    ("left", "ArrowLeft"),
    ("right", "ArrowRight"),
];

/// `KeyboardEvent.key`: the typed character, or the key's name. A key that
/// only starts a composition is `Dead`, one with neither `Unidentified`.
///
/// A keystroke without a character still names a character key: the one at
/// that position on a US layout, also for keys that type nothing (the JIS
/// 半角/全角 key reads as `` ` ``). It is only taken for a shortcut.
fn key_value(keystroke: &Keystroke) -> String {
    let key = keystroke.key.as_str();
    if let Some(&(_, name)) = NAMED.iter().find(|(gpui, _)| *gpui == key) {
        return name.to_owned();
    }
    // What the key types, also a full-width space and AltGr's characters.
    if let Some(typed) = keystroke.key_char.as_deref()
        && typed.chars().count() == 1
        && !typed.chars().any(char::is_control)
    {
        return typed.to_owned();
    }
    if key == "space" {
        " ".to_owned()
    } else if key.starts_with("dead_") {
        "Dead".to_owned()
    } else if key.len() > 1
        && key.starts_with('f')
        && key.get(1..).is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
    {
        key.to_uppercase()
    } else if key.chars().count() == 1 && (keystroke.modifiers.control || keystroke.modifiers.alt) {
        // With Ctrl or Alt held no character may be given.
        key.to_owned()
    } else {
        "Unidentified".to_owned()
    }
}

/// The physical key of a platform's key code: an XKB keycode on Linux, a scan
/// code (`0xE0xx` when extended) on Windows, a virtual key code on macOS.
fn physical(keycode: Option<u32>) -> Option<PhysicalKey> {
    keycode.map(|code| {
        let key = if cfg!(target_os = "windows") {
            u16::try_from(code).ok().and_then(|scan| PhysicalKey::from_windows_scan(scan, false))
        } else if cfg!(target_os = "macos") {
            u16::try_from(code).ok().and_then(PhysicalKey::from_macos)
        } else {
            PhysicalKey::from_xkb(code)
        };
        key.unwrap_or(PhysicalKey::Unidentified)
    })
}

/// `keystroke` typing the characters `typed`, the system's own account of the
/// press, for a platform whose typed character leaves Caps Lock out (macOS).
/// What Caps Lock does is the layout's to say: a letter in upper case, or on
/// some layouts another character. A key that types no character stays one,
/// and a control character is not taken.
pub fn with_system_characters(keystroke: &Keystroke, typed: &str) -> Keystroke {
    let mut keystroke = keystroke.clone();
    if keystroke.key_char.is_some() && !typed.is_empty() && !typed.chars().any(char::is_control) {
        keystroke.key_char = Some(typed.to_owned());
    }
    keystroke
}

/// The key event of a keystroke. `shift` is read from the window: GPUI leaves
/// it out of a keystroke that types a shifted symbol. `keycode` is the
/// platform's key code, where it gives one.
pub fn key_event(
    keystroke: &Keystroke,
    modifiers: Modifiers,
    keycode: Option<u32>,
    repeat: bool,
) -> KeyEvent {
    KeyEvent {
        key: key_value(keystroke),
        code: physical(keycode),
        ctrl: keystroke.modifiers.control,
        alt: keystroke.modifiers.alt,
        meta: keystroke.modifiers.platform,
        shift: modifiers.shift || keystroke.modifiers.shift,
        repeat,
    }
}

/// The keys held down. A platform may send a held key again without saying it
/// is a repeat (X11 does), so a press of a key not yet let go counts as one.
#[derive(Debug, Default)]
pub struct HeldKeys(HashSet<u32>);

impl HeldKeys {
    /// Takes a press and says whether it repeats one.
    pub fn press(&mut self, keycode: Option<u32>, is_held: bool) -> bool {
        let again = keycode.is_some_and(|code| !self.0.insert(code));
        is_held || again
    }

    pub fn release(&mut self, keycode: Option<u32>) {
        if let Some(code) = keycode {
            self.0.remove(&code);
        }
    }

    /// Forgets every key, when releases may have gone elsewhere.
    pub fn clear(&mut self) {
        self.0.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stroke(key: &str, typed: Option<&str>) -> Keystroke {
        Keystroke { modifiers: Modifiers::default(), key: key.into(), key_char: typed.map(Into::into) }
    }

    fn event(keystroke: &Keystroke) -> KeyEvent {
        key_event(keystroke, Modifiers::default(), None, false)
    }

    #[test]
    fn a_keystroke_is_named_as_keyboard_event_key_names_it() {
        for (key, typed, name) in [
            ("a", Some("a"), "a"),
            ("a", Some("A"), "A"),
            ("space", Some(" "), " "),
            ("space", Some("\u{3000}"), "\u{3000}"),
            ("enter", Some("\n"), "Enter"),
            ("backspace", None, "Backspace"),
            ("2", Some("\""), "\""),
            ("up", None, "ArrowUp"),
            ("f12", None, "F12"),
            ("dead_acute", None, "Dead"),
            ("henkan", None, "Unidentified"),
            ("`", None, "Unidentified"),
            ("\\", Some("¥"), "¥"),
        ] {
            assert_eq!(event(&stroke(key, typed)).key, name, "{key} {typed:?}");
        }
    }

    #[test]
    fn a_shortcut_without_a_character_keeps_its_letter() {
        let mut keystroke = stroke("l", None);
        keystroke.modifiers.alt = true;
        assert_eq!(event(&keystroke).key, "l");
    }

    /// The key codes of the 1 key and the JIS ¥ and ろ keys, as this system
    /// gives them to `physical`.
    const CODES: (u32, u32, u32) = if cfg!(target_os = "windows") {
        (0x02, 0x7d, 0x73)
    } else if cfg!(target_os = "macos") {
        (0x12, 0x5d, 0x5e)
    } else {
        (10, 132, 97)
    };

    #[test]
    fn shift_is_read_beside_a_symbol_and_the_position_beside_the_character() {
        let (digit_1, yen, ro) = CODES;
        let shift = Modifiers { shift: true, ..Modifiers::default() };
        let symbol = key_event(&stroke("!", Some("!")), shift, Some(digit_1), false);
        assert!(symbol.shift);
        assert_eq!(symbol.code, Some(PhysicalKey::Digit1));
        // The JIS ¥ and ろ keys both type a backslash.
        let backslash = stroke("\\", Some("\\"));
        let code = |keycode| key_event(&backslash, Modifiers::default(), Some(keycode), false).code;
        assert_eq!(code(yen), Some(PhysicalKey::IntlYen));
        assert_eq!(code(ro), Some(PhysicalKey::IntlRo));
        assert_eq!(code(5000), Some(PhysicalKey::Unidentified));
        assert_eq!(event(&backslash).code, None);
    }

    #[test]
    fn the_system_says_what_caps_lock_types() {
        let typed = |key: &str, key_char: Option<&str>, system: &str| {
            with_system_characters(&stroke(key, key_char), system).key_char.map(|c| c.to_string())
        };
        assert_eq!(typed("a", Some("a"), "A").as_deref(), Some("A"));
        // French Numerical: Caps Lock gives the digit of the é key.
        assert_eq!(typed("é", Some("é"), "2").as_deref(), Some("2"));
        assert_eq!(typed("enter", Some("\n"), "\r").as_deref(), Some("\n"));
        assert_eq!(typed("a", Some("a"), "").as_deref(), Some("a"));
        // A named key has characters of the system's private range.
        assert_eq!(typed("up", None, "\u{f700}"), None);
    }

    #[test]
    fn a_key_not_let_go_repeats() {
        let mut held = HeldKeys::default();
        assert!(!held.press(Some(38), false));
        assert!(held.press(Some(38), false));
        assert!(!held.press(Some(39), false));
        held.release(Some(38));
        assert!(!held.press(Some(38), false));
        held.clear();
        assert!(!held.press(Some(39), false));
        // A platform that says so is believed without a keycode.
        assert!(held.press(None, true));
        assert!(!held.press(None, false));
    }
}
