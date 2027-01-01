// SPDX-License-Identifier: GPL-2.0-or-later
//! What the key popover is given and what it asks for.

use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::{Bounds, Pixels};
use pipette_keycodes::{Keycode, KeycodeTable};

use super::super::labels::KeyLabels;
use super::super::popover_model::PopoverSettings;

/// Which values the owner can hold.
pub type RawAllowed = Rc<dyn Fn(i64) -> bool>;

#[derive(Clone)]
pub struct KeyPopoverProps {
    pub table: Arc<KeycodeTable>,
    /// The edited key's bounds in the window.
    pub anchor: Bounds<Pixels>,
    /// The key's keycode.
    pub current: i64,
    /// The layers offered to LT and LM.
    pub layers: u32,
    /// The layer under edit; with more than one layer it shows the sidebar.
    pub current_layer: Option<u32>,
    pub layer_names: Arc<Vec<String>>,
    pub settings: PopoverSettings,
    /// The keycode before the last change, which Undo puts back.
    pub previous: Option<i64>,
    /// The keycode Redo puts back.
    pub next: Option<i64>,
    /// The legends of the active Key Label pack.
    pub labels: Option<Arc<KeyLabels>>,
    /// Which values the Code tab may apply; every value without it.
    pub raw_allowed: Option<RawAllowed>,
}

impl KeyPopoverProps {
    pub fn new(table: Arc<KeycodeTable>, anchor: Bounds<Pixels>, current: i64) -> Self {
        Self {
            table,
            anchor,
            current,
            layers: 16,
            current_layer: None,
            layer_names: Arc::default(),
            settings: PopoverSettings::default(),
            previous: None,
            next: None,
            labels: None,
            raw_allowed: None,
        }
    }

    pub(super) fn sidebar(&self) -> bool {
        self.current_layer.is_some() && self.layers > 1
    }
}

/// What the popover asks of its owner.
#[derive(Clone, Debug, PartialEq)]
pub enum PopoverEvent {
    /// A plain keycode was chosen.
    Select(Arc<Keycode>),
    /// A keycode number: `advance` for a choice, not set while the wrapper
    /// alone is being set up.
    Raw {
        code: i64,
        advance: bool,
    },
    /// The modifiers of a mod mask changed, for an owner that takes them.
    ModMask(i64),
    /// The sidebar asks for another layer.
    Layer(u32),
    Undo,
    Redo,
    /// The choice is done: close, or move on.
    Confirm,
    /// Escape, a press outside, the close button or a resize.
    Close,
}
