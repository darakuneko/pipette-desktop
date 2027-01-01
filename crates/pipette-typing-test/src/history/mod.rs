// SPDX-License-Identifier: GPL-2.0-or-later
//! The History view's filters and statistics, and the comparison against
//! earlier runs.

mod comparison;
mod condition;
mod period;
mod stats;
mod table;

pub use comparison::{
    BaselineKind, ComparisonBaseline, ComparisonStats, compute_comparison, condition_key, matching_results,
    result_condition_key,
};
pub use condition::{DistinctCondition, derive_distinct_conditions, format_condition_label};
pub use period::{DEFAULT_PERIOD_FILTER, PeriodFilter, cutoff_for_period, filter_results_by_period};
pub use stats::{TypingTestStats, compute_stats, personal_bests};
pub use table::{
    AccuracyPoint, CSV_HEADERS, HistoryTab, MAX_TABLE_ROWS, ModeFilter, SortColumn, SortDirection,
    TextChoice, TextSources, accuracy_trend, build_csv, build_results_csv, classify_result_tab,
    escape_csv_field, export_filter_slug, file_import_texts, filter_tab_results, mode_detail, sort_results,
};
