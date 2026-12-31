// SPDX-License-Identifier: GPL-2.0-or-later
//! The typing test screen: the words and their guides, the figures of the
//! run, the keymap and the controls, drawn from a [`TypingTestHost`] that the
//! session feeds with the key matrix.
//!
//! The application gives [`TypingScreen`] a [`TypingSetup`] and its
//! [`TypingPorts`], answers its [`TypingEvent`]s and tells it what changes
//! outside: the config, the history, the paused test and the keymap. Results,
//! run logs and the paused test are handed to the [`TypingStore`] as soon as
//! the host asks, on whichever thread that is.
//!
//! [`TypingTestHost`]: pipette_typing_test::host::TypingTestHost

mod composition;
mod controls;
mod dialogs;
mod entropy;
mod guide;
mod keys;
mod layout;
mod ports;
mod screen;
mod view;
mod words;

use gpui_kit::{App, Global, KeyBinding, NoAction};

pub use entropy::SystemEntropy;
pub use keys::key_event;
pub use ports::{TypingPorts, TypingStore};
pub use screen::{Supplied, TypingEvent, TypingOptions, TypingScreen, TypingSetup};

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
