// SPDX-License-Identifier: GPL-2.0-or-later
//! The selectable values and defaults of the Weak Spot Settings, and how a
//! partly set config resolves against them.

use pipette_js_json::Value;

use crate::config::{DecayHalfLife, MissWindow, WeakSpotDetailSettings};
use crate::js;
use crate::value::{self, ObjectBuilder};
use crate::weak_spot::scoring::{
    DEFAULT_MIN_MISS_COUNT, DEFAULT_MIN_TIMING_OBSERVATIONS, DEFAULT_SLOWNESS_RATIO_THRESHOLD,
    DEFAULT_STALL_MULTIPLE, DEFAULT_STALL_RATE_THRESHOLD, ScoringSettings,
};
use crate::words::weighting::DEFAULT_WEAK_SPOT_BIAS_RATIO;

pub const MISS_THRESHOLD_OPTIONS: [f64; 5] = [1.0, 2.0, 3.0, 5.0, 10.0];
pub const SLOWNESS_RATIO_OPTIONS: [f64; 5] = [1.2, 1.5, 2.0, 2.5, 3.0];
/// Shown as percents.
pub const STALL_RATE_OPTIONS: [f64; 5] = [0.1, 0.2, 0.3, 0.4, 0.5];
pub const STALL_MULTIPLE_OPTIONS: [f64; 5] = [1.5, 2.0, 2.5, 3.0, 4.0];
pub const MIN_TIMING_SAMPLES_OPTIONS: [f64; 5] = [5.0, 10.0, 15.0, 25.0, 50.0];
pub const MISS_WINDOW_OPTIONS: [MissWindow; 5] = [
    MissWindow::Rows(10.0),
    MissWindow::Rows(25.0),
    MissWindow::Rows(50.0),
    MissWindow::Rows(100.0),
    MissWindow::All,
];
pub const DECAY_HALF_LIFE_OPTIONS: [DecayHalfLife; 4] =
    [DecayHalfLife::None, DecayHalfLife::Days(7.0), DecayHalfLife::Days(14.0), DecayHalfLife::Days(30.0)];
/// Shown as percents.
pub const BIAS_RATIO_OPTIONS: [f64; 5] = [0.2, 0.4, 0.6, 0.8, 1.0];
pub const DEFAULT_MISS_WINDOW: MissWindow = MissWindow::Rows(50.0);
pub const DEFAULT_DECAY_HALF_LIFE: DecayHalfLife = DecayHalfLife::None;

/// The settings that decide which tokens are weak.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DetectionSettings {
    pub scoring: ScoringSettings,
    pub miss_window: MissWindow,
    pub decay_half_life_days: DecayHalfLife,
}

impl Default for DetectionSettings {
    fn default() -> Self {
        Self {
            scoring: ScoringSettings::default(),
            miss_window: DEFAULT_MISS_WINDOW,
            decay_half_life_days: DEFAULT_DECAY_HALF_LIFE,
        }
    }
}

/// Every setting with its value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedSettings {
    pub detection: DetectionSettings,
    /// How often a draw takes a weighted word.
    pub bias_ratio: f64,
}

pub fn resolve_weak_spot_settings(raw: Option<&WeakSpotDetailSettings>) -> ResolvedSettings {
    let raw = raw.cloned().unwrap_or_default();
    ResolvedSettings {
        detection: DetectionSettings {
            scoring: ScoringSettings {
                miss_threshold: raw.miss_threshold.unwrap_or(DEFAULT_MIN_MISS_COUNT),
                slowness_ratio: raw.slowness_ratio.unwrap_or(DEFAULT_SLOWNESS_RATIO_THRESHOLD),
                stall_rate: raw.stall_rate.unwrap_or(DEFAULT_STALL_RATE_THRESHOLD),
                stall_multiple: raw.stall_multiple.unwrap_or(DEFAULT_STALL_MULTIPLE),
                min_timing_samples: raw.min_timing_samples.unwrap_or(DEFAULT_MIN_TIMING_OBSERVATIONS),
            },
            miss_window: raw.miss_window.unwrap_or(DEFAULT_MISS_WINDOW),
            decay_half_life_days: raw.decay_half_life_days.unwrap_or(DEFAULT_DECAY_HALF_LIFE),
        },
        bias_ratio: raw.bias_ratio.unwrap_or(DEFAULT_WEAK_SPOT_BIAS_RATIO),
    }
}

impl ResolvedSettings {
    /// The `weakSpotSettings` snapshot of a saved result.
    pub fn to_value(&self) -> Value {
        let d = &self.detection;
        ObjectBuilder::new()
            .number("missThreshold", d.scoring.miss_threshold)
            .number("slownessRatio", d.scoring.slowness_ratio)
            .number("stallRate", d.scoring.stall_rate)
            .number("stallMultiple", d.scoring.stall_multiple)
            .number("minTimingSamples", d.scoring.min_timing_samples)
            .set("missWindow", d.miss_window.to_value())
            .set("decayHalfLifeDays", d.decay_half_life_days.to_value())
            .number("biasRatio", self.bias_ratio)
            .build()
    }
}

/// The part of a profile cache key that the detection settings make.
pub fn detection_settings_key(settings: &DetectionSettings) -> String {
    let s = &settings.scoring;
    let text = |v: Value| match v {
        Value::Number(n) => js::number_to_string(n),
        other => other.as_str().unwrap_or_default().to_owned(),
    };
    [
        js::number_to_string(s.miss_threshold),
        js::number_to_string(s.slowness_ratio),
        js::number_to_string(s.stall_rate),
        js::number_to_string(s.stall_multiple),
        js::number_to_string(s.min_timing_samples),
        text(settings.miss_window.to_value()),
        text(settings.decay_half_life_days.to_value()),
    ]
    .join(",")
}

/// Leaves only the fields that differ from the default; `None` when none do.
pub fn prune_weak_spot_settings(next: &WeakSpotDetailSettings) -> Option<WeakSpotDetailSettings> {
    let keep = |value: Option<f64>, default: f64| value.filter(|v| *v != default);
    let pruned = WeakSpotDetailSettings {
        miss_threshold: keep(next.miss_threshold, DEFAULT_MIN_MISS_COUNT),
        slowness_ratio: keep(next.slowness_ratio, DEFAULT_SLOWNESS_RATIO_THRESHOLD),
        stall_rate: keep(next.stall_rate, DEFAULT_STALL_RATE_THRESHOLD),
        stall_multiple: keep(next.stall_multiple, DEFAULT_STALL_MULTIPLE),
        min_timing_samples: keep(next.min_timing_samples, DEFAULT_MIN_TIMING_OBSERVATIONS),
        miss_window: next.miss_window.filter(|v| *v != DEFAULT_MISS_WINDOW),
        decay_half_life_days: next.decay_half_life_days.filter(|v| *v != DEFAULT_DECAY_HALF_LIFE),
        bias_ratio: keep(next.bias_ratio, DEFAULT_WEAK_SPOT_BIAS_RATIO),
    };
    (pruned != WeakSpotDetailSettings::default()).then_some(pruned)
}

/// A saved `weakSpotSettings` snapshot when all eight fields are there and
/// well typed, with only those fields.
pub(crate) fn sanitize_snapshot(raw: &Value) -> Option<Value> {
    const FIELDS: [(&str, Option<&str>); 8] = [
        ("missThreshold", None),
        ("slownessRatio", None),
        ("stallRate", None),
        ("stallMultiple", None),
        ("minTimingSamples", None),
        ("missWindow", Some("all")),
        ("decayHalfLifeDays", Some("none")),
        ("biasRatio", None),
    ];
    let mut out = ObjectBuilder::new();
    for (key, text) in FIELDS {
        let field = value::get(raw, key)?;
        let valid = match field {
            Value::Number(n) => n.is_finite(),
            Value::String(_) => text.is_some() && field.as_str() == text,
            _ => false,
        };
        if !valid {
            return None;
        }
        out = out.set(key, field.clone());
    }
    Some(out.build())
}
