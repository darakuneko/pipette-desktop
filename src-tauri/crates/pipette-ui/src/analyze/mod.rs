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
mod export;
mod export_modal;
mod export_upload;
mod filter_modal;
mod finger_modal;
mod goal;
mod header;
mod heatmap;
mod heatmap_view;
mod interval;
mod layer;
mod model;
mod page;
mod pane;
mod ports;
mod queries;
mod screen;
mod stat;
mod state;
mod store_panel;
mod summary;
mod text;
mod wpm;

pub(crate) use backend::comparison_layout;
pub use backend::{Backend, SessionSettings, Sync};
pub use page::{AnalyzePage, PageEvent, SPLIT_MIN_WIDTH};
pub use ports::{
    AnalyzePorts, AnalyzeServices, AnalyzeSettings, Answer, ConditionChange, ConditionError, Data, Filters,
    HubRequest, Query, SavedCondition, SavedConditions, Scope, StoredSettings, Window,
};
pub use screen::{AnalyzeEvent, AnalyzeScreen};
pub use state::PaneState;
