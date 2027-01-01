// SPDX-License-Identifier: GPL-2.0-or-later
//! The typing style cell: the nearest of the eight typist clusters of CHI
//! 2018 Table 4 (`TYPIST_CLUSTER_CENTROIDS`).
//!
//! An approximation, not the paper's clustering, which used the relative
//! rhythm of 38 bigrams. This compares speed, intervals, error rates and KSPC
//! as z-scores, by root mean square. Rollover is left out as this app
//! under-observes it, and the uncorrected error rate as the three error
//! classes already hold it.

use pipette_keycodes::KeycodeTable;
use pipette_stats::benchmarks::{
    self, BenchmarkStat, TYPIST_CLUSTER_CENTROIDS, TypistClusterCentroid, benchmark_z,
};
use pipette_stats::js;
use serde::Serialize;

use crate::bigram::{
    BigramEntry, HistTotal, KeycodeFingers, aggregate_in_word_bigram_classes, class_avg_or_none,
};

/// The measures that can be compared; absent ones are left out.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TypistFeatures {
    pub wpm: Option<f64>,
    pub iki_ms: Option<f64>,
    pub left_iki_ms: Option<f64>,
    pub right_iki_ms: Option<f64>,
    pub alternation_iki_ms: Option<f64>,
    pub substitution_pct: Option<f64>,
    pub omission_pct: Option<f64>,
    pub insertion_pct: Option<f64>,
    pub kspc: Option<f64>,
}

/// A measure's value, the population figure it is scored against and the
/// cluster's value.
type Dimension = (Option<f64>, BenchmarkStat, fn(&TypistClusterCentroid) -> f64);

fn dimensions(features: &TypistFeatures) -> [Dimension; 9] {
    [
        (features.wpm, benchmarks::BENCHMARK_WPM, |c| c.wpm),
        (features.iki_ms, benchmarks::BENCHMARK_IKI_MS, |c| c.iki_ms),
        (features.left_iki_ms, benchmarks::BENCHMARK_LEFT_HAND_IKI_MS, |c| c.left_iki_ms),
        (features.right_iki_ms, benchmarks::BENCHMARK_RIGHT_HAND_IKI_MS, |c| c.right_iki_ms),
        (features.alternation_iki_ms, benchmarks::BENCHMARK_ALTERNATION_IKI_MS, |c| c.alternation_iki_ms),
        (features.substitution_pct, benchmarks::BENCHMARK_SUBSTITUTION_RATE_PCT, |c| c.substitution_pct),
        (features.omission_pct, benchmarks::BENCHMARK_OMISSION_RATE_PCT, |c| c.omission_pct),
        (features.insertion_pct, benchmarks::BENCHMARK_INSERTION_RATE_PCT, |c| c.insertion_pct),
        (features.kspc, benchmarks::BENCHMARK_KSPC, |c| c.kspc),
    ]
}

/// A nearest cluster farther than this is no match.
pub const TYPIST_MAX_MATCH_RMS: f64 = 2.0;
/// The two nearest clusters must differ by this much. Below the closest pair
/// of clusters on every subset of measures.
pub const TYPIST_MIN_MARGIN_RMS: f64 = 0.01;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NoMatchReason {
    TooFar,
    Ambiguous,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TypistBasis {
    /// The error rates were among the measures.
    Full,
    RhythmOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum TypistClassification {
    /// Speed, the interval or two of the three hand intervals are missing.
    Unknown {
        reason: UnknownReason,
    },
    NoMatch {
        reason: NoMatchReason,
    },
    Matched {
        cluster_id: u8,
        distance: f64,
        basis: TypistBasis,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum UnknownReason {
    MissingCore,
}

pub fn classify_typist(features: &TypistFeatures) -> TypistClassification {
    let hands =
        [features.left_iki_ms, features.right_iki_ms, features.alternation_iki_ms].iter().flatten().count();
    if features.wpm.is_none() || features.iki_ms.is_none() || hands < 2 {
        return TypistClassification::Unknown { reason: UnknownReason::MissingCore };
    }
    let used: Vec<_> = dimensions(features)
        .into_iter()
        .filter_map(|(value, stat, of)| Some((stat, of, benchmark_z(value?, stat))))
        .collect();
    let mut ranked: Vec<(u8, f64)> = TYPIST_CLUSTER_CENTROIDS
        .iter()
        .map(|centroid| {
            let sum = used.iter().fold(0.0, |sum, &(stat, of, z)| {
                let diff = z - benchmark_z(of(centroid), stat);
                sum + diff * diff
            });
            (centroid.id, (sum / used.len() as f64).sqrt())
        })
        .collect();
    ranked.sort_by(|a, b| js::compare(a.1, b.1));
    let (best, runner_up) = (ranked[0], ranked[1]);
    if best.1 > TYPIST_MAX_MATCH_RMS {
        return TypistClassification::NoMatch { reason: NoMatchReason::TooFar };
    }
    if runner_up.1 - best.1 < TYPIST_MIN_MARGIN_RMS {
        return TypistClassification::NoMatch { reason: NoMatchReason::Ambiguous };
    }
    let errors = features.substitution_pct.is_some()
        && features.omission_pct.is_some()
        && features.insertion_pct.is_some();
    TypistClassification::Matched {
        cluster_id: best.0,
        distance: best.1,
        basis: if errors { TypistBasis::Full } else { TypistBasis::RhythmOnly },
    }
}

/// The average interval over every pair, with enough pairs.
pub fn typist_iki_from_entries(entries: &[BigramEntry]) -> Option<f64> {
    let mut total = HistTotal::default();
    for entry in entries {
        total.add(entry.count, &entry.hist);
    }
    class_avg_or_none(&total)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TypistHandIkis {
    pub left_iki_ms: Option<f64>,
    pub right_iki_ms: Option<f64>,
    pub alternation_iki_ms: Option<f64>,
}

/// The hand-class intervals of the in-word pairs, as the paper takes them.
pub fn typist_hand_ikis_from_entries(
    table: &KeycodeTable,
    entries: &[BigramEntry],
    fingers: &KeycodeFingers,
    vial_protocol: Option<i32>,
) -> TypistHandIkis {
    if fingers.is_empty() {
        return TypistHandIkis::default();
    }
    let classes = aggregate_in_word_bigram_classes(table, entries, fingers, vial_protocol);
    TypistHandIkis {
        left_iki_ms: class_avg_or_none(&classes.totals.left),
        right_iki_ms: class_avg_or_none(&classes.totals.right),
        alternation_iki_ms: class_avg_or_none(&classes.totals.alternation),
    }
}
