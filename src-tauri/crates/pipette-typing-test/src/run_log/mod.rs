// SPDX-License-Identifier: GPL-2.0-or-later
//! The raw keystroke log of a Typing Test run: its shape, the recorder that
//! joins key presses with the characters they type, and what the
//! application does with it.

pub mod cache;
pub mod recorder;
mod types;

pub use types::{MAX_RUN_LOG_BYTES, MAX_RUN_LOG_EVENTS, RunKeystroke, RunKeystrokeLog, RunWord};
