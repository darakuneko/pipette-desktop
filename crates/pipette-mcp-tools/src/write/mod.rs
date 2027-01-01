// SPDX-License-Identifier: GPL-2.0-or-later
//! The writes. A tool first makes its [`Plan`] from the keyboard it was asked
//! for, then the plan takes the steps every write takes (run.rs).

pub(crate) mod entries;
pub(crate) mod files;
pub(crate) mod keys;
pub(crate) mod layout;
pub(crate) mod lighting;
pub(crate) mod macros;
pub(crate) mod qmk;
pub(crate) mod restore;
mod run;

use std::sync::Arc;

use pipette_js_json::Object;
use pipette_keyboard_data::{MacroAction, VilFile};
use pipette_session::{DynamicEntry, EncoderWrite, KeyWrite, Keyboard, LightingChange};
use serde_json::{Map, Value};

use crate::args::Args;
use crate::ports::ApprovalRequest;
use crate::shown::Shown;
use crate::{McpTools, Result};
pub(crate) use run::{CANCELLED, QUITTING, SWITCHED};

/// Gives the values a request shows as they are, as one comparable string.
pub(crate) type Read = Arc<dyn Fn(&Keyboard) -> String + Send + Sync>;

/// Where the values a request shows as "before" are read.
pub(crate) enum Before {
    Keyboard(Read),
    /// The finger assignments of the keyboard's settings file.
    Fingers,
}

/// What is written once approved.
#[derive(Debug)]
pub(crate) enum Act {
    Keys(Vec<KeyWrite>),
    LayerName { layer: usize, name: String },
    Fingers(Object),
    Entry { index: usize, entry: DynamicEntry },
    Encoder(EncoderWrite),
    LayoutOptions(u32),
    Macros { buffer: Vec<u8>, parsed: Vec<Vec<MacroAction>> },
    Qmk { qsid: u16, data: Vec<u8> },
    Lighting(Vec<LightingChange>),
    Restore { file: Box<VilFile>, source: restore::Source },
}

/// A write as the tool read it: what would change and how.
pub(crate) struct Plan {
    pub request: ApprovalRequest,
    pub has_changes: bool,
    pub before: Before,
    /// What `before` read when the tool was called.
    pub seen: String,
    /// Whether the keyboard must be unlocked for it.
    pub unlock: bool,
    pub act: Act,
    /// What the tool answers besides `changed` and `backupId`.
    pub summary: Map<String, Value>,
}

/// The fields of a `json!` object.
pub(crate) fn summary(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

/// A plan over the values of the keyboard.
pub(crate) struct Planned<'a>(pub &'a Keyboard);

impl Planned<'_> {
    /// `read` as the "before" of a plan, with what it reads now.
    pub(crate) fn before(
        &self,
        read: impl Fn(&Keyboard) -> String + Send + Sync + 'static,
    ) -> (Before, String) {
        let read: Read = Arc::new(read);
        let seen = read(self.0);
        (Before::Keyboard(read), seen)
    }
}

impl McpTools {
    /// The plan of the write `tool` on the keyboard `shown`.
    pub(crate) async fn plan(&self, tool: &str, args: &Args, shown: &Shown) -> Result<Plan> {
        let keyboard = &shown.keyboard;
        match tool {
            "set_keys" => keys::set_keys(args, keyboard),
            "set_layer_name" => keys::set_layer_name(args, keyboard),
            "set_finger_assignment" => {
                keys::set_finger_assignment(args, keyboard, &self.settings(&shown.uid)?)
            }
            "set_combo" => entries::set_entry(entries::Kind::Combo, args, keyboard),
            "set_tap_dance" => entries::set_entry(entries::Kind::TapDance, args, keyboard),
            "set_key_override" => entries::set_entry(entries::Kind::KeyOverride, args, keyboard),
            "set_alt_repeat_key" => entries::set_entry(entries::Kind::AltRepeatKey, args, keyboard),
            "set_macro" => macros::set_macro(args, keyboard),
            "set_qmk_setting" => qmk::set_qmk_setting(args, keyboard),
            "set_lighting" => lighting::set_lighting(args, keyboard),
            "set_encoder" => layout::set_encoder(args, keyboard),
            "set_layout_options" => layout::set_layout_options(args, keyboard),
            "restore_snapshot" => self.restore_plan(args, shown).await,
            _ => Err(format!("unknown tool {tool}")),
        }
    }
}
