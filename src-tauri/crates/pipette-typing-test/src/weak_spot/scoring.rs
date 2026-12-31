// SPDX-License-Identifier: GPL-2.0-or-later
//! The statistics of one token. A token is weak when it was missed often, or
//! is typed slowly or with long stalls compared with the user's own median.

use crate::js;

pub const DEFAULT_MIN_TIMING_OBSERVATIONS: f64 = 15.0;
pub const DEFAULT_SLOWNESS_RATIO_THRESHOLD: f64 = 1.5;
pub const DEFAULT_STALL_RATE_THRESHOLD: f64 = 0.2;
pub const DEFAULT_STALL_MULTIPLE: f64 = 2.0;
pub const DEFAULT_MIN_MISS_COUNT: f64 = 2.0;

/// The most misses a token's score counts.
const MISS_CAP: f64 = 20.0;
const SLOW_COMPONENT_SCALE: f64 = 5.0;
const STALL_COMPONENT_SCALE: f64 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScoringSettings {
    pub miss_threshold: f64,
    pub slowness_ratio: f64,
    pub stall_rate: f64,
    pub stall_multiple: f64,
    pub min_timing_samples: f64,
}

impl Default for ScoringSettings {
    fn default() -> Self {
        Self {
            miss_threshold: DEFAULT_MIN_MISS_COUNT,
            slowness_ratio: DEFAULT_SLOWNESS_RATIO_THRESHOLD,
            stall_rate: DEFAULT_STALL_RATE_THRESHOLD,
            stall_multiple: DEFAULT_STALL_MULTIPLE,
            min_timing_samples: DEFAULT_MIN_TIMING_OBSERVATIONS,
        }
    }
}

/// The median; 0 without values.
pub fn median(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mid = sorted.len() / 2;
    let at = |i: usize| sorted.get(i).copied().unwrap_or_default();
    if sorted.len() % 2 == 0 { (at(mid - 1) + at(mid)) / 2.0 } else { at(mid) }
}

/// Weighs an estimate down toward 0 when it rests on few observations.
pub fn shrink(value: f64, n: f64, n0: f64) -> f64 {
    value * (n / (n + n0))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TokenTimingStats {
    pub n: usize,
    pub median_interval_ms: f64,
    pub stall_rate: f64,
}

/// The timing statistics of a token, or `None` with too few samples.
pub fn compute_token_timing_stats(
    intervals: &[f64],
    scope_median_ms: f64,
    settings: &ScoringSettings,
) -> Option<TokenTimingStats> {
    if (intervals.len() as f64) < settings.min_timing_samples {
        return None;
    }
    let stalls = intervals.iter().filter(|&&v| v > scope_median_ms * settings.stall_multiple).count();
    Some(TokenTimingStats {
        n: intervals.len(),
        median_interval_ms: median(intervals),
        stall_rate: stalls as f64 / intervals.len() as f64,
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TokenWeaknessVerdict {
    pub is_weak: bool,
    pub miss_weak: bool,
    pub slow_weak: bool,
    pub stall_weak: bool,
    /// The sampling weight, 0 unless weak.
    pub score: f64,
}

pub fn evaluate_token_weakness(
    miss_count: f64,
    timing: Option<TokenTimingStats>,
    scope_median_ms: f64,
    settings: &ScoringSettings,
) -> TokenWeaknessVerdict {
    let timed = timing.filter(|_| scope_median_ms > 0.0);
    let miss_weak = miss_count >= settings.miss_threshold;
    let slow_weak = timed.is_some_and(|t| t.median_interval_ms / scope_median_ms >= settings.slowness_ratio);
    let stall_weak = timing.is_some_and(|t| t.stall_rate >= settings.stall_rate);
    let is_weak = miss_weak || slow_weak || stall_weak;
    let mut score = 0.0;
    if is_weak {
        let miss = if miss_count > 0.0 { libm::log1p(js::min(miss_count, MISS_CAP)) } else { 0.0 };
        let (mut slow, mut stall) = (0.0, 0.0);
        if let Some(t) = timed {
            let n = t.n as f64;
            let excess = js::max(0.0, t.median_interval_ms / scope_median_ms - 1.0);
            slow = shrink(excess, n, settings.min_timing_samples) * SLOW_COMPONENT_SCALE;
            stall = shrink(t.stall_rate, n, settings.min_timing_samples) * STALL_COMPONENT_SCALE;
        }
        score = miss + slow + stall;
    }
    TokenWeaknessVerdict { is_weak, miss_weak, slow_weak, stall_weak, score }
}
