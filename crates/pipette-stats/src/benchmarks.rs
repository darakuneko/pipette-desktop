// SPDX-License-Identifier: GPL-2.0-or-later
//! Population reference statistics for the benchmark overlays.
//!
//! Source: Dhakal, Feit, Kristensson, Oulasvirta, "Observations on Typing
//! from 136 Million Keystrokes", CHI 2018, DOI 10.1145/3173574.3174220,
//! 168,960 participants transcribing English. They are context, not
//! thresholds of good or bad typing.
//!
//! The four hand-class interval figures exclude word-initiation bigrams;
//! compare them only with values that do the same.

use serde::Serialize;

/// A population mean and standard deviation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct BenchmarkStat {
    pub mean: f64,
    pub sd: f64,
}

const fn stat(mean: f64, sd: f64) -> BenchmarkStat {
    BenchmarkStat { mean, sd }
}

pub const BENCHMARK_WPM: BenchmarkStat = stat(51.56, 20.20);
pub const BENCHMARK_IKI_MS: BenchmarkStat = stat(238.66, 111.60);
pub const BENCHMARK_KEYPRESS_DURATION_MS: BenchmarkStat = stat(116.25, 23.88);
pub const BENCHMARK_UNCORRECTED_ERROR_RATE_PCT: BenchmarkStat = stat(1.17, 1.43);
pub const BENCHMARK_ERROR_CORRECTION_RATE_PCT: BenchmarkStat = stat(6.31, 4.48);
pub const BENCHMARK_KSPC: BenchmarkStat = stat(1.173, 0.094);
pub const BENCHMARK_LEFT_HAND_IKI_MS: BenchmarkStat = stat(215.23, 96.80);
pub const BENCHMARK_RIGHT_HAND_IKI_MS: BenchmarkStat = stat(203.60, 99.13);
pub const BENCHMARK_ALTERNATION_IKI_MS: BenchmarkStat = stat(198.26, 103.95);
pub const BENCHMARK_LETTER_REPETITION_IKI_MS: BenchmarkStat = stat(176.36, 70.26);
pub const BENCHMARK_ROLLOVER_RATIO_PCT: BenchmarkStat = stat(25.00, 17.00);
// The three error-class rates come from a 783-participant subsample.
pub const BENCHMARK_SUBSTITUTION_RATE_PCT: BenchmarkStat = stat(1.65, 1.43);
pub const BENCHMARK_OMISSION_RATE_PCT: BenchmarkStat = stat(0.80, 0.57);
pub const BENCHMARK_INSERTION_RATE_PCT: BenchmarkStat = stat(0.67, 0.48);

/// Faster than about 90% of participants.
pub const BENCHMARK_FAST_TYPIST_WPM: f64 = 78.0;
/// Slower than about 90% of participants.
pub const BENCHMARK_SLOW_TYPIST_WPM: f64 = 26.0;

/// The summary measures of one of the paper's eight typist clusters
/// (Table 4).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TypistClusterCentroid {
    /// 1 to 8.
    pub id: u8,
    pub wpm: f64,
    pub rollover_pct: f64,
    pub iki_ms: f64,
    pub left_iki_ms: f64,
    pub right_iki_ms: f64,
    pub alternation_iki_ms: f64,
    pub uncorrected_error_pct: f64,
    pub omission_pct: f64,
    pub insertion_pct: f64,
    pub substitution_pct: f64,
    pub kspc: f64,
}

#[rustfmt::skip]
const fn centroid(id: u8, v: [f64; 11]) -> TypistClusterCentroid {
    let [wpm, rollover_pct, iki_ms, left_iki_ms, right_iki_ms, alternation_iki_ms,
        uncorrected_error_pct, omission_pct, insertion_pct, substitution_pct, kspc] = v;
    TypistClusterCentroid {
        id, wpm, rollover_pct, iki_ms, left_iki_ms, right_iki_ms, alternation_iki_ms,
        uncorrected_error_pct, omission_pct, insertion_pct, substitution_pct, kspc,
    }
}

#[rustfmt::skip]
pub const TYPIST_CLUSTER_CENTROIDS: [TypistClusterCentroid; 8] = [
    centroid(1, [46.5, 19.98, 245.8, 221.9, 218.5, 202.1, 1.260, 0.70, 0.59, 1.7, 1.177]),
    centroid(2, [48.12, 19.29, 235.3, 217.0, 216.2, 185.3, 1.313, 0.90, 0.77, 2.0, 1.179]),
    centroid(3, [52.36, 24.44, 214.9, 205.3, 203.8, 175.4, 1.263, 0.92, 0.81, 1.7, 1.186]),
    centroid(4, [53.12, 26.23, 212.3, 204.6, 192.7, 174.5, 1.187, 0.80, 0.76, 1.6, 1.175]),
    centroid(5, [53.87, 21.17, 205.3, 205.9, 199.9, 159.3, 1.220, 0.90, 0.64, 1.8, 1.185]),
    centroid(6, [56.50, 27.20, 197.8, 180.5, 179.8, 161.2, 1.147, 0.81, 0.67, 1.7, 1.176]),
    centroid(7, [64.59, 35.75, 181.9, 173.1, 163.2, 153.9, 1.094, 0.71, 0.63, 1.6, 1.162]),
    centroid(8, [68.35, 37.76, 161.9, 159.5, 150.1, 138.2, 0.969, 0.61, 0.64, 1.1, 1.158]),
];

/// `(value - mean) / sd`, without a check of the statistic.
pub fn benchmark_z(value: f64, stat: BenchmarkStat) -> f64 {
    (value - stat.mean) / stat.sd
}

/// Where a value sits against the population, without a judgement: a lower
/// interval is faster.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BenchmarkPositionLabel {
    FarBelow,
    Below,
    Average,
    Above,
    FarAbove,
}

impl BenchmarkPositionLabel {
    /// The last part of the `analyze.benchmark.position.*` keys.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::FarBelow => "farBelow",
            Self::Below => "below",
            Self::Average => "average",
            Self::Above => "above",
            Self::FarAbove => "farAbove",
        }
    }

    pub fn key(self) -> String {
        format!("analyze.benchmark.position.{}", self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct BenchmarkPosition {
    pub z: f64,
    pub label: BenchmarkPositionLabel,
}

/// The distance of `value` from the mean in standard deviations; `None` for
/// a value or statistic that cannot give one.
pub fn benchmark_position(value: f64, stat: BenchmarkStat) -> Option<BenchmarkPosition> {
    if !value.is_finite() || !stat.mean.is_finite() || !stat.sd.is_finite() || stat.sd <= 0.0 {
        return None;
    }
    let z = benchmark_z(value, stat);
    let abs = z.abs();
    let label = if abs <= 0.5 {
        BenchmarkPositionLabel::Average
    } else if abs <= 1.5 {
        if z < 0.0 { BenchmarkPositionLabel::Below } else { BenchmarkPositionLabel::Above }
    } else if z < 0.0 {
        BenchmarkPositionLabel::FarBelow
    } else {
        BenchmarkPositionLabel::FarAbove
    };
    Some(BenchmarkPosition { z, label })
}
