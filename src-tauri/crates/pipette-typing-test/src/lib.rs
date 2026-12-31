// SPDX-License-Identifier: GPL-2.0-or-later
//! The Typing Test without its screens (`src/renderer/typing-test` and the
//! non-visual parts of the editor around it): the run and its input methods,
//! word supply, results and history, weak spot training, the run keystroke
//! log and the timelines.
//!
//! [`host::TypingTestHost`] is a test view as an application drives it. It
//! takes events and the time ([`run_state::Now`]) as arguments and its
//! random draws from an [`entropy::Entropy`], has no timers and does no I/O,
//! so a recorded sequence of events gives the same states again.
//!
//! Strings are [`JsString`]s: results and run logs are compared, sliced and
//! saved by UTF-16 code units, and are read and written as
//! `JSON.parse` / `JSON.stringify` do.

pub mod analytics;
pub mod config;
pub mod entropy;
pub mod errors;
pub mod expected_char;
pub mod heatmap;
pub mod history;
pub mod host;
pub mod ime;
mod js;
pub mod kana_initial;
pub mod kana_input;
pub mod kana_script;
pub mod key;
pub mod matrix;
pub mod memory;
pub mod metrics;
pub mod missed;
pub mod results;
pub mod romaji;
pub mod run_log;
pub mod run_state;
mod state_json;
pub mod timeline;
pub mod typing_test;
mod value;
pub mod view_model;
pub mod weak_spot;
pub mod words;
pub mod wpm_daily_trend;

pub use pipette_js_json::JsString;
