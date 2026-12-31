// SPDX-License-Identifier: GPL-2.0-or-later
//! What the owner of a keyboard widget passes in, and what the widget
//! reports back.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

use gpui_kit::{Bounds, Modifiers, Pixels, SharedString};
use pipette_layout::{EncoderPos, KeyPosition, KleKey, MatrixPos};

use super::fill::{Fill, Part};
use super::heatmap::Heatmap;
use super::legend::KeyLegend;

/// One keycode of the keyboard: a key, or one direction of an encoder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Slot {
    Key(MatrixPos),
    Encoder(EncoderPos),
}

impl Slot {
    /// The slot of a key; `None` for one whose label names no position.
    pub fn of(key: &KleKey) -> Option<Self> {
        match key.position {
            KeyPosition::Switch(pos) => pos.map(Self::Key),
            KeyPosition::Encoder(pos) => pos.map(Self::Encoder),
        }
    }

    pub(super) fn position(self) -> KeyPosition {
        match self {
            Self::Key(pos) => KeyPosition::Switch(Some(pos)),
            Self::Encoder(pos) => KeyPosition::Encoder(Some(pos)),
        }
    }
}

/// The keys that just changed. They flash once, for
/// [`FLASH_DURATION`](super::FLASH_DURATION) from `started_at`.
#[derive(Clone, Debug, PartialEq)]
pub struct Flash {
    pub slots: Arc<HashSet<Slot>>,
    /// Taken from the app's clock (`BackgroundExecutor::now`). A new value
    /// starts the flash again.
    pub started_at: Instant,
}

/// The states of the keys. Encoders know `selected`, `selected_mask_part`,
/// `remapped`, `flash` and `dimmed` only.
///
/// Two sets of marks are equal when they would paint the same; the shared
/// values are compared by content.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct KeyMarks {
    pub selected: Option<Slot>,
    /// The selection is on the inner rectangle of a tap/hold key.
    pub selected_mask_part: bool,
    pub multi_selected: Arc<HashSet<Slot>>,
    pub pressed: Arc<HashSet<Slot>>,
    pub highlighted: Arc<HashSet<Slot>>,
    pub ever_pressed: Arc<HashSet<Slot>>,
    /// Legends an active key label layout changes.
    pub remapped: Arc<HashSet<Slot>>,
    /// Keys drawn at half strength.
    pub dimmed: Arc<HashSet<Slot>>,
    pub flash: Option<Flash>,
    pub heatmap: Option<Arc<Heatmap>>,
    /// A fill of the owner's choosing, such as a finger colour or
    /// [`Fill::Duplicate`]. Every state above wins over it.
    pub fills: Arc<HashMap<Slot, Fill>>,
}

/// How the widget behaves.
#[derive(Clone, Debug, PartialEq)]
pub struct KeyboardOptions {
    /// Keys take no click and keep the default cursor.
    pub read_only: bool,
    /// A key can be dragged onto another to swap their keycodes.
    pub drag_swap: bool,
    /// The half of a tap/hold key under the pointer takes the hover fill.
    pub hover_mask_parts: bool,
    /// Hover is reported only over the outer part of a tap/hold key.
    pub hover_outer_part_only: bool,
    /// Whether a selected key is filled, not only outlined.
    pub selected_fill: bool,
    /// The keyboard used to pick keycodes: the key under the pointer takes
    /// the hover fill and multi-selection is a light accent.
    pub picker: bool,
    /// The legends show what a key label layout would produce, not what the
    /// keys type.
    pub simulated: bool,
    /// The name of the keyboard for assistive technology.
    pub label: SharedString,
    /// Whether the keyboard takes the focus and the keys. Off where key
    /// presses belong to someone else, as in a key tester or a typing test.
    /// A read-only keyboard takes none either way.
    pub keyboard_access: bool,
}

impl Default for KeyboardOptions {
    fn default() -> Self {
        Self {
            read_only: false,
            drag_swap: false,
            hover_mask_parts: false,
            hover_outer_part_only: false,
            selected_fill: true,
            picker: false,
            simulated: false,
            label: SharedString::default(),
            keyboard_access: true,
        }
    }
}

/// Everything a keyboard widget draws. The widget keeps the last value and
/// rebuilds only what a change reaches: the geometry and texts follow `keys`,
/// `legends`, `scale` and `wires` (compared by pointer for the shared ones).
#[derive(Clone, Debug)]
pub struct KeyboardProps {
    /// The keys to draw, as `pipette_layout::visible_keys` gives them.
    pub keys: Arc<[KleKey]>,
    pub legends: Arc<HashMap<Slot, KeyLegend>>,
    /// The keymap scale, 1 = 100%. The UI zoom applies on top of it.
    pub scale: f64,
    pub marks: KeyMarks,
    /// Turns the matrix wire overlay on; the map overrides the position a
    /// key is wired as.
    pub wires: Option<Arc<HashMap<MatrixPos, MatrixPos>>>,
    pub options: KeyboardOptions,
}

impl Default for KeyboardProps {
    fn default() -> Self {
        Self {
            keys: Arc::from(Vec::new()),
            legends: Arc::default(),
            scale: 1.,
            marks: KeyMarks::default(),
            wires: None,
            options: KeyboardOptions::default(),
        }
    }
}

/// The modifiers a click or a key press came with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClickModifiers {
    /// Ctrl, or the platform key (Cmd).
    pub ctrl: bool,
    pub shift: bool,
}

impl From<Modifiers> for ClickModifiers {
    fn from(modifiers: Modifiers) -> Self {
        Self { ctrl: modifiers.control || modifiers.platform, shift: modifiers.shift }
    }
}

/// A button other than the left one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuxButton {
    Middle,
    Right,
}

/// What the user did. `shape` is the index in [`Scene::shapes`](super::Scene)
/// of the key that was hit: a layout may draw one position twice. `bounds`
/// are that key's bounding box in window coordinates, for placing a bubble or
/// a popover next to it.
#[derive(Clone, Debug, PartialEq)]
pub enum KeyboardEvent {
    /// The left button went down on a part of a key.
    Press {
        slot: Slot,
        shape: usize,
        part: Part,
        bounds: Bounds<Pixels>,
    },
    Click {
        slot: Slot,
        shape: usize,
        part: Part,
        modifiers: ClickModifiers,
        bounds: Bounds<Pixels>,
    },
    /// Follows the second `Click` on the same key and part.
    DoubleClick {
        slot: Slot,
        shape: usize,
        part: Part,
        bounds: Bounds<Pixels>,
    },
    AuxClick {
        slot: Slot,
        shape: usize,
        part: Part,
        button: AuxButton,
        bounds: Bounds<Pixels>,
    },
    /// A left click that no key takes: beside the keys, released on another
    /// key than it pressed, or on a key of a read-only keyboard.
    BackgroundClick {
        modifiers: ClickModifiers,
    },
    /// The pointer is over a part of a key; sent again for the other half of
    /// a tap/hold key. With `hover_outer_part_only` the inner rectangle counts
    /// as outside.
    HoverStart {
        slot: Slot,
        shape: usize,
        part: Part,
        bounds: Bounds<Pixels>,
    },
    /// Ends the last `HoverStart`; comes before the next one.
    HoverEnd,
    DragStart {
        from: Slot,
    },
    /// The drag is over, with or without a swap. Comes before `Swap`.
    DragEnd,
    Swap {
        from: Slot,
        to: Slot,
    },
}
