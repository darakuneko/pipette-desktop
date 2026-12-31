// SPDX-License-Identifier: GPL-2.0-or-later
//! The Analyze screen (src/renderer/components/analyze/): the typing
//! analytics of a keyboard under filters, one tab at a time.
//!
//! The application gives [`AnalyzeScreen`] its [`AnalyzePorts`]. It reads
//! through [`AnalyzeServices`], whose answers are computed off the window's
//! thread, and writes settings through [`AnalyzeSettings`]. The
//! calculations are those of `pipette-analyze`.

mod activity;
mod backend;
mod bigrams;
mod bigrams_view;
mod by_app;
mod calendar;
pub mod chart;
mod comparison;
mod ergonomics;
mod filter_modal;
mod goal;
mod header;
mod heatmap;
mod heatmap_view;
mod interval;
mod layer;
mod model;
mod pane;
mod ports;
mod queries;
mod screen;
mod stat;
mod state;
mod summary;
mod text;
mod wpm;

pub use backend::{Backend, SessionSettings, Sync};
pub use ports::{
    AnalyzePorts, AnalyzeServices, AnalyzeSettings, Answer, Data, Filters, Query, Scope, StoredSettings,
    Window,
};
pub use screen::{AnalyzeEvent, AnalyzeScreen};
pub use state::PaneState;
