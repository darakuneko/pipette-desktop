// SPDX-License-Identifier: GPL-2.0-or-later
//! The typing test screen: the settings panel and its dialogs, the words and
//! their guides, the figures of the run, the keymap and the controls, drawn
//! from a [`TypingTestHost`] that the session feeds with the key matrix.
//!
//! The application gives [`TypingScreen`] a [`TypingSetup`] and its
//! [`TypingPorts`], and tells it what changes outside: the keyboard's
//! settings, the keymap and the imported texts. The screen reads word lists,
//! texts and results through [`TypingServices`] and writes the keyboard's
//! settings through [`TypingSettings`]. Results, run logs and the paused test
//! are handed to the [`TypingStore`] as soon as the host asks, on whichever
//! thread that is.
//!
//! [`TypingTestHost`]: pipette_typing_test::host::TypingTestHost

mod actions;
mod chart;
mod closer;
mod comparison;
mod composition;
mod config_ops;
mod controls;
mod dead_keys;
mod dialogs;
mod entropy;
mod guide;
mod heat;
mod history;
mod input;
mod keys;
mod language;
mod layout;
mod missed;
mod panel;
mod ports;
mod result_name;
mod romaji_dialog;
mod screen;
mod services;
mod settings;
mod stats;
mod stored;
mod timeline;
mod tip;
mod view;
mod view_only;
mod weak_spot_dialog;
mod words;
mod zoomed;

use gpui_kit::{App, Global, KeyBinding, NoAction};

pub use closer::TypingCloser;
pub use dead_keys::{Dead, DeadKeys};
pub use entropy::SystemEntropy;
pub use keys::key_event;
pub use ports::{TypingPorts, TypingStore};
pub use screen::{TypingOptions, TypingScreen, TypingScreenEvent, TypingSetup};
pub use services::{Answer, TypingServices};
pub use settings::{TypingPrefs, TypingSettings};

/// The key context of the screen.
const KEY_CONTEXT: &str = "TypingTest";

struct Bound;
impl Global for Bound {}

/// Keeps Tab for the test: the window's root would move the focus with it.
fn bind_keys(cx: &mut App) {
    if !cx.has_global::<Bound>() {
        cx.bind_keys([
            KeyBinding::new("tab", NoAction, Some(KEY_CONTEXT)),
            KeyBinding::new("shift-tab", NoAction, Some(KEY_CONTEXT)),
        ]);
        cx.set_global(Bound);
    }
}
