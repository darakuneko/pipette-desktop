// SPDX-License-Identifier: GPL-2.0-or-later
//! Saved results: their shape, how a finished run becomes one, and reading
//! the persisted ones.

mod builder;
mod result;
mod sanitize;

pub use builder::{
    ResultInput, build_typing_test_result, compute_consistency, compute_raw_wpm, derive_mode2,
};
pub use result::{TypingTestResult, config_key, is_pb_for_config, result_name_chips, trim_results};
pub use sanitize::{is_non_neg_int, is_valid_typing_test_result, sanitize_typing_test_result};

pub use pipette_stats::kspc::{compute_kspc, format_kspc};
pub use pipette_stats::results::material_label;
