// SPDX-License-Identifier: GPL-2.0-or-later
//! The keystroke events a test reports, and the hooks that receive them.

use pipette_js_json::{JsString, Value};

use crate::value::ObjectBuilder;

crate::config::string_enum!(
    /// What a press resolved to on a tap-hold key.
    MatrixAction {
        Tap => "tap",
        Hold => "hold",
    }
);

crate::config::string_enum!(
    /// Where a keystroke was seen: the polled key matrix or a key event.
    KeystrokeKind {
        Matrix => "matrix",
        Char => "char",
    }
);

/// A press in the key matrix.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MatrixPress {
    pub row: u32,
    pub col: u32,
    /// The layer the keycode was taken from.
    pub layer: u32,
    pub keycode: u16,
    pub ts: f64,
    /// Set for a classified tap-hold press.
    pub action: Option<MatrixAction>,
    /// Whether the press before was still held; `None` when not observed.
    pub overlap: Option<bool>,
    /// The gap since the frame before, on the first press of a frame.
    pub poll_gap_ms: Option<f64>,
    /// When the keyboard can have sent the character of the press: the press
    /// itself, or for a tap-hold key and the presses behind one, when it was
    /// known to be a tap or a hold. Not part of the analytics payload.
    pub typed_ts: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AnalyticsEvent {
    /// `repeat` is not part of the payload.
    Char {
        key: JsString,
        ts: f64,
        repeat: bool,
    },
    Matrix(MatrixPress),
    MatrixRelease {
        row: u32,
        col: u32,
        layer: u32,
        keycode: u16,
        ts: f64,
        duration_ms: f64,
    },
}

impl AnalyticsEvent {
    /// The payload as the typing analytics takes it, without the keyboard
    /// and test fields.
    pub fn to_value(&self) -> Value {
        let position = |kind: &str, row: u32, col: u32, layer: u32, keycode: u16, ts: f64| {
            ObjectBuilder::new()
                .set("kind", kind)
                .number("row", row.into())
                .number("col", col.into())
                .number("layer", layer.into())
                .number("keycode", keycode.into())
                .number("ts", ts)
        };
        match self {
            AnalyticsEvent::Char { key, ts, .. } => {
                ObjectBuilder::new().set("kind", "char").string("key", key).number("ts", *ts).build()
            }
            AnalyticsEvent::Matrix(p) => position("matrix", p.row, p.col, p.layer, p.keycode, p.ts)
                .opt("action", p.action.map(|a| Value::from(a.as_str())))
                .opt("overlap", p.overlap)
                .opt_number("pollGapMs", p.poll_gap_ms)
                .build(),
            AnalyticsEvent::MatrixRelease { row, col, layer, keycode, ts, duration_ms } => {
                position("matrix-release", *row, *col, *layer, *keycode, *ts)
                    .number("durationMs", *duration_ms)
                    .build()
            }
        }
    }
}

/// A matrix press as it is registered, before it may wait behind a
/// tap-hold key. The two closures work out their value only when called.
pub struct Registration<'a> {
    pub run_id: &'a str,
    pub row: u32,
    pub col: u32,
    pub ts: f64,
    pub word_index: usize,
    pub expected_char: &'a dyn Fn() -> Option<JsString>,
    pub mistake_key: &'a dyn Fn() -> Option<JsString>,
    pub window_focused: bool,
}

/// A typed character before the run takes it in.
pub struct CharContext<'a> {
    pub run_id: &'a str,
    pub word_index: usize,
    pub expected_char: &'a dyn Fn() -> Option<JsString>,
    pub mistake_key: &'a dyn Fn() -> Option<JsString>,
    pub window_focused: bool,
    /// Kana input's verdict on this key.
    pub correct: &'a dyn Fn() -> Option<bool>,
}

/// The receiver of a test's keystrokes.
pub trait AnalyticsHooks {
    /// What is decided about a keystroke when it happens (whether it is
    /// recorded and under which tags), kept with it until it is emitted.
    type Prepared: Clone;

    /// Accepts a keystroke, or `None` to drop it for good.
    fn prepare(&mut self, kind: KeystrokeKind, window_focused: bool) -> Option<Self::Prepared>;

    /// Ships an accepted event, possibly later than its keystroke.
    fn emit(&mut self, prepared: Self::Prepared, event: AnalyticsEvent);

    fn note_registration(&mut self, _registration: Registration<'_>) {}

    fn note_char_context(&mut self, _context: CharContext<'_>) {}
}
