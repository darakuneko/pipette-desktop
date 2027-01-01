// SPDX-License-Identifier: GPL-2.0-or-later
//! What an apply leaves out, to be shown to the user.

/// A place of a keyboard or of a file.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    Key {
        layer: u32,
        row: u32,
        col: u32,
    },
    Encoder {
        layer: u32,
        index: u32,
        direction: u32,
    },
    LayoutOptions,
    /// All macros at once.
    MacroBuffer,
    Macro {
        index: usize,
    },
    TapDance {
        index: usize,
    },
    Combo {
        index: usize,
    },
    KeyOverride {
        index: usize,
    },
    AltRepeatKey {
        index: usize,
    },
    QmkSetting {
        qsid: u16,
    },
    LayerName {
        layer: usize,
    },
    /// A property name of the file that names no position or setting.
    FileKey {
        key: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipReason {
    /// The keyboard has no such position, entry or setting.
    NotOnKeyboard,
    /// A keycode of the place is no key of the keyboard: its number is none,
    /// its protocol lacks the key, or its name is unknown here.
    NoSuchKeycode,
    /// The keyboard's current value is not known, so a failed apply could not
    /// put it back.
    CurrentUnknown,
    /// A macro that would lose text, a keycode or a delay; the keyboard's own
    /// macro stays.
    Macro,
    /// The file's macro buffer is full to its last byte, with no 0 to end it:
    /// the firmware would play no macro, so the keyboard's own all stay.
    Unterminated,
    /// The value in the file cannot be written.
    InvalidValue,
}

/// A place that is not written. The keyboard keeps what it has there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    pub place: Place,
    pub reason: SkipReason,
}

impl Skipped {
    pub fn new(place: Place, reason: SkipReason) -> Self {
        Self { place, reason }
    }
}
