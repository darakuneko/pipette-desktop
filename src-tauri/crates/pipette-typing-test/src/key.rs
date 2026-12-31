// SPDX-License-Identifier: GPL-2.0-or-later
//! Key events: the character a key types, the physical key it came from and
//! the modifiers.

/// Defines the physical keys and their platform numbers.
macro_rules! physical_keys {
    ($($name:ident: $evdev:expr, $scan:expr, $mac:expr;)*) => {
        /// A physical key position, named as `KeyboardEvent.code`. `IntlYen`
        /// and `IntlRo` (the JIS ¥ and ろ keys) are apart from `Backslash`,
        /// although their characters can all be `\\`.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum PhysicalKey {
            $($name,)*
            /// A key without a name here: it types no kana.
            Unidentified,
        }

        /// Each key with its Linux evdev code, its Windows scan code (`0xE0xx`
        /// for an extended key) and its macOS virtual key code; 0 where the
        /// platform has none, except `KeyA`, whose macOS code is 0.
        const TABLE: &[(PhysicalKey, u16, u16, u16)] = &[
            $((PhysicalKey::$name, $evdev, $scan, $mac),)*
        ];

        impl PhysicalKey {
            /// The `KeyboardEvent.code` of the key.
            pub fn code(self) -> &'static str {
                match self {
                    $(PhysicalKey::$name => stringify!($name),)*
                    PhysicalKey::Unidentified => "Unidentified",
                }
            }

            /// The key of a `KeyboardEvent.code`.
            pub fn from_code(code: &str) -> Option<Self> {
                match code {
                    $(stringify!($name) => Some(PhysicalKey::$name),)*
                    "Unidentified" => Some(PhysicalKey::Unidentified),
                    _ => None,
                }
            }
        }
    };
}

/// No platform number.
const NONE: u16 = u16::MAX;

physical_keys! {
    KeyA: 30, 0x1e, 0x00;
    KeyB: 48, 0x30, 0x0b;
    KeyC: 46, 0x2e, 0x08;
    KeyD: 32, 0x20, 0x02;
    KeyE: 18, 0x12, 0x0e;
    KeyF: 33, 0x21, 0x03;
    KeyG: 34, 0x22, 0x05;
    KeyH: 35, 0x23, 0x04;
    KeyI: 23, 0x17, 0x22;
    KeyJ: 36, 0x24, 0x26;
    KeyK: 37, 0x25, 0x28;
    KeyL: 38, 0x26, 0x25;
    KeyM: 50, 0x32, 0x2e;
    KeyN: 49, 0x31, 0x2d;
    KeyO: 24, 0x18, 0x1f;
    KeyP: 25, 0x19, 0x23;
    KeyQ: 16, 0x10, 0x0c;
    KeyR: 19, 0x13, 0x0f;
    KeyS: 31, 0x1f, 0x01;
    KeyT: 20, 0x14, 0x11;
    KeyU: 22, 0x16, 0x20;
    KeyV: 47, 0x2f, 0x09;
    KeyW: 17, 0x11, 0x0d;
    KeyX: 45, 0x2d, 0x07;
    KeyY: 21, 0x15, 0x10;
    KeyZ: 44, 0x2c, 0x06;
    Digit0: 11, 0x0b, 0x1d;
    Digit1: 2, 0x02, 0x12;
    Digit2: 3, 0x03, 0x13;
    Digit3: 4, 0x04, 0x14;
    Digit4: 5, 0x05, 0x15;
    Digit5: 6, 0x06, 0x17;
    Digit6: 7, 0x07, 0x16;
    Digit7: 8, 0x08, 0x1a;
    Digit8: 9, 0x09, 0x1c;
    Digit9: 10, 0x0a, 0x19;
    Minus: 12, 0x0c, 0x1b;
    Equal: 13, 0x0d, 0x18;
    IntlYen: 124, 0x7d, 0x5d;
    IntlRo: 89, 0x73, 0x5e;
    IntlBackslash: 86, 0x56, 0x0a;
    BracketLeft: 26, 0x1a, 0x21;
    BracketRight: 27, 0x1b, 0x1e;
    Backslash: 43, 0x2b, 0x2a;
    Semicolon: 39, 0x27, 0x29;
    Quote: 40, 0x28, 0x27;
    Backquote: 41, 0x29, 0x32;
    Comma: 51, 0x33, 0x2b;
    Period: 52, 0x34, 0x2f;
    Slash: 53, 0x35, 0x2c;
    Space: 57, 0x39, 0x31;
    Enter: 28, 0x1c, 0x24;
    NumpadEnter: 96, 0xe01c, 0x4c;
    Backspace: 14, 0x0e, 0x33;
    Tab: 15, 0x0f, 0x30;
    Escape: 1, 0x01, 0x35;
    CapsLock: 58, 0x3a, 0x39;
    ShiftLeft: 42, 0x2a, 0x38;
    ShiftRight: 54, 0x36, 0x3c;
    ControlLeft: 29, 0x1d, 0x3b;
    ControlRight: 97, 0xe01d, 0x3e;
    AltLeft: 56, 0x38, 0x3a;
    AltRight: 100, 0xe038, 0x3d;
    MetaLeft: 125, 0xe05b, 0x37;
    MetaRight: 126, 0xe05c, 0x36;
    ContextMenu: 127, 0xe05d, 0x6e;
    F1: 59, 0x3b, 0x7a;
    F2: 60, 0x3c, 0x78;
    F3: 61, 0x3d, 0x63;
    F4: 62, 0x3e, 0x76;
    F5: 63, 0x3f, 0x60;
    F6: 64, 0x40, 0x61;
    F7: 65, 0x41, 0x62;
    F8: 66, 0x42, 0x64;
    F9: 67, 0x43, 0x65;
    F10: 68, 0x44, 0x6d;
    F11: 87, 0x57, 0x67;
    F12: 88, 0x58, 0x6f;
    F13: 183, 0x64, 0x69;
    F14: 184, 0x65, 0x6b;
    F15: 185, 0x66, 0x71;
    F16: 186, 0x67, 0x6a;
    F17: 187, 0x68, 0x40;
    F18: 188, 0x69, 0x4f;
    F19: 189, 0x6a, 0x50;
    F20: 190, 0x6b, 0x5a;
    F21: 191, 0x6c, NONE;
    F22: 192, 0x6d, NONE;
    F23: 193, 0x6e, NONE;
    F24: 194, 0x76, NONE;
    PrintScreen: 99, 0xe037, NONE;
    ScrollLock: 70, 0x46, NONE;
    Pause: 119, 0x45, NONE;
    Insert: 110, 0xe052, 0x72;
    Delete: 111, 0xe053, 0x75;
    Home: 102, 0xe047, 0x73;
    End: 107, 0xe04f, 0x77;
    PageUp: 104, 0xe049, 0x74;
    PageDown: 109, 0xe051, 0x79;
    ArrowUp: 103, 0xe048, 0x7e;
    ArrowLeft: 105, 0xe04b, 0x7b;
    ArrowRight: 106, 0xe04d, 0x7c;
    ArrowDown: 108, 0xe050, 0x7d;
    NumLock: 69, 0xe045, 0x47;
    NumpadDivide: 98, 0xe035, 0x4b;
    NumpadMultiply: 55, 0x37, 0x43;
    NumpadSubtract: 74, 0x4a, 0x4e;
    NumpadAdd: 78, 0x4e, 0x45;
    NumpadDecimal: 83, 0x53, 0x41;
    NumpadComma: 121, 0x7e, 0x5f;
    NumpadEqual: 117, 0x59, 0x51;
    Numpad0: 82, 0x52, 0x52;
    Numpad1: 79, 0x4f, 0x53;
    Numpad2: 80, 0x50, 0x54;
    Numpad3: 81, 0x51, 0x55;
    Numpad4: 75, 0x4b, 0x56;
    Numpad5: 76, 0x4c, 0x57;
    Numpad6: 77, 0x4d, 0x58;
    Numpad7: 71, 0x47, 0x59;
    Numpad8: 72, 0x48, 0x5b;
    Numpad9: 73, 0x49, 0x5c;
    Lang1: 122, 0x72, 0x68;
    Lang2: 123, 0x71, 0x66;
    Lang3: 90, NONE, NONE;
    Lang4: 91, NONE, NONE;
    Lang5: 85, NONE, NONE;
    KanaMode: 93, 0x70, NONE;
    Convert: 92, 0x79, NONE;
    NonConvert: 94, 0x7b, NONE;
    AudioVolumeMute: 113, 0xe020, 0x4a;
    AudioVolumeDown: 114, 0xe02e, 0x49;
    AudioVolumeUp: 115, 0xe030, 0x48;
}

impl PhysicalKey {
    /// The key of a Linux evdev code.
    pub fn from_evdev(code: u32) -> Option<Self> {
        TABLE.iter().find(|&&(_, evdev, _, _)| u32::from(evdev) == code).map(|&(key, ..)| key)
    }

    /// The key of an XKB keycode, which is the evdev code plus 8 (X11 and
    /// Wayland).
    pub fn from_xkb(keycode: u32) -> Option<Self> {
        keycode.checked_sub(8).and_then(Self::from_evdev)
    }

    /// The key of a Windows scan code; `extended` is the `E0` prefix, which
    /// can also be in the code as `0xE0xx`.
    pub fn from_windows_scan(scan: u16, extended: bool) -> Option<Self> {
        let scan = if extended { 0xe000 | (scan & 0x00ff) } else { scan };
        TABLE.iter().find(|&&(_, _, win, _)| win == scan && win != NONE).map(|&(key, ..)| key)
    }

    /// The key of a macOS virtual key code.
    pub fn from_macos(keycode: u16) -> Option<Self> {
        TABLE.iter().find(|&&(_, _, _, mac)| mac == keycode && mac != NONE).map(|&(key, ..)| key)
    }
}

/// A key press. `key` is what `KeyboardEvent.key` says: the typed character,
/// or a name such as `Enter`, `Backspace`, `Shift` or `Process`. `shift` is
/// its own field because a toolkit may report no Shift modifier on a shifted
/// symbol.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeyEvent {
    pub key: String,
    /// `None` for an event without a physical key (inserted text); a key
    /// this enum does not name is `Unidentified`.
    pub code: Option<PhysicalKey>,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
    pub shift: bool,
    /// Sent again while the key is held down (`KeyboardEvent.repeat`). The
    /// matrix saw one press, so only the first of these can be joined to it.
    pub repeat: bool,
}

impl KeyEvent {
    pub fn new(key: impl Into<String>) -> Self {
        Self { key: key.into(), ..Self::default() }
    }

    /// The event the test sees for a key down in the window, or `None` when
    /// the key is left to the system: during a composition, with Meta, and
    /// with Ctrl but not Alt. A key that an input method took (`Process`)
    /// is read back from its physical key.
    pub fn for_test(mut self, composing: bool) -> Option<Self> {
        if composing {
            return None;
        }
        if self.key == "Process" {
            self.key = match self.code? {
                PhysicalKey::Space => " ",
                PhysicalKey::Enter | PhysicalKey::NumpadEnter => "Enter",
                PhysicalKey::Backspace => "Backspace",
                _ => return None,
            }
            .to_owned();
        }
        (!self.meta && !(self.ctrl && !self.alt)).then_some(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_jis_keys_stay_apart_from_backslash() {
        assert_eq!(PhysicalKey::from_xkb(132), Some(PhysicalKey::IntlYen));
        assert_eq!(PhysicalKey::from_xkb(97), Some(PhysicalKey::IntlRo));
        assert_eq!(PhysicalKey::from_xkb(51), Some(PhysicalKey::Backslash));
        assert_eq!(PhysicalKey::from_windows_scan(0x7d, false), Some(PhysicalKey::IntlYen));
        assert_eq!(PhysicalKey::from_windows_scan(0x73, false), Some(PhysicalKey::IntlRo));
        assert_eq!(PhysicalKey::from_macos(0x5d), Some(PhysicalKey::IntlYen));
        assert_eq!(PhysicalKey::from_macos(0x5e), Some(PhysicalKey::IntlRo));
    }

    #[test]
    fn extended_scan_codes_are_their_own_keys() {
        assert_eq!(PhysicalKey::from_windows_scan(0x1c, false), Some(PhysicalKey::Enter));
        assert_eq!(PhysicalKey::from_windows_scan(0x1c, true), Some(PhysicalKey::NumpadEnter));
        assert_eq!(PhysicalKey::from_windows_scan(0xe01c, false), Some(PhysicalKey::NumpadEnter));
        assert_eq!(PhysicalKey::from_macos(0), Some(PhysicalKey::KeyA));
        assert_eq!(PhysicalKey::from_evdev(0), None);
        assert_eq!(PhysicalKey::from_xkb(3), None);
    }

    #[test]
    fn codes_and_numbers_are_unique_and_round_trip() {
        for (i, &(key, evdev, win, mac)) in TABLE.iter().enumerate() {
            assert_eq!(PhysicalKey::from_code(key.code()), Some(key));
            for &(other, o_evdev, o_win, o_mac) in TABLE.iter().skip(i + 1) {
                assert!(evdev == NONE || evdev != o_evdev, "{key:?} {other:?}");
                assert!(win == NONE || win != o_win, "{key:?} {other:?}");
                assert!(mac == NONE || mac != o_mac, "{key:?} {other:?}");
            }
        }
    }

    #[test]
    fn system_shortcuts_and_composition_are_not_for_the_test() {
        let key = |key: &str| KeyEvent::new(key);
        assert!(key("a").for_test(false).is_some());
        assert!(key("a").for_test(true).is_none());
        assert!(KeyEvent { meta: true, ..key("a") }.for_test(false).is_none());
        assert!(KeyEvent { ctrl: true, ..key("a") }.for_test(false).is_none());
        assert!(KeyEvent { ctrl: true, alt: true, ..key("@") }.for_test(false).is_some());
        let taken = KeyEvent { code: Some(PhysicalKey::Space), ..key("Process") };
        assert_eq!(taken.for_test(false).map(|e| e.key), Some(" ".to_owned()));
        assert!(KeyEvent { code: Some(PhysicalKey::KeyA), ..key("Process") }.for_test(false).is_none());
        assert!(key("Process").for_test(false).is_none());
    }
}
