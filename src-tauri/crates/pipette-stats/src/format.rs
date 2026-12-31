// SPDX-License-Identifier: GPL-2.0-or-later
//! Number, duration and date formatters, the medians they summarize with,
//! and the stat card both screens fill.

use serde::Serialize;

use crate::{EMPTY_STAT_VALUE, LocalZone, js};

/// One stat card: the view translates `label_key` and `description_key`
/// (with `description_params`); `value` and `context` are the text to show,
/// a line break in `context` starting a new line.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SummaryItem {
    pub label_key: &'static str,
    pub value: String,
    pub unit: Option<String>,
    pub context: Option<String>,
    pub description_key: Option<&'static str>,
    pub description_params: Vec<(&'static str, String)>,
}

impl SummaryItem {
    pub fn new(label_key: &'static str, value: impl Into<String>) -> Self {
        Self { label_key, value: value.into(), ..Self::default() }
    }

    pub fn context(mut self, context: impl Into<String>) -> Self {
        self.context = Some(context.into());
        self
    }

    pub fn description(mut self, key: &'static str) -> Self {
        self.description_key = Some(key);
        self
    }
}

/// `1h 23m`, `45m 30s` or `45s`; `0s` for nothing.
pub fn format_active_duration(ms: f64) -> String {
    if !ms.is_finite() || ms <= 0.0 {
        return "0s".to_owned();
    }
    let total = (ms / 1_000.0).floor();
    let hours = (total / 3_600.0).floor();
    let minutes = ((total % 3_600.0) / 60.0).floor();
    let seconds = total % 60.0;
    if hours > 0.0 {
        format!("{}h {}m", js::number(hours), js::number(minutes))
    } else if minutes > 0.0 {
        format!("{}m {}s", js::number(minutes), js::number(seconds))
    } else {
        format!("{}s", js::number(seconds))
    }
}

/// `M:SS` for a run's length in seconds.
pub fn format_duration(seconds: f64) -> String {
    let minutes = (seconds / 60.0).floor();
    format!("{}:{:0>2}", js::number(minutes), js::number(seconds % 60.0))
}

/// The tick label of a time-series chart: `MM-DD HH:mm` below a day,
/// `MM-DD` from a day up.
pub fn format_bucket_axis_label(zone: &LocalZone, ms: f64, bucket_ms: f64) -> String {
    let Some(p) = zone.parts(ms) else {
        return if bucket_ms >= 86_400_000.0 { "NaN-NaN" } else { "NaN-NaN NaN:NaN" }.to_owned();
    };
    if bucket_ms >= 86_400_000.0 {
        format!("{:02}-{:02}", p.month, p.day)
    } else {
        format!("{:02}-{:02} {:02}:{:02}", p.month, p.day, p.hour, p.minute)
    }
}

/// `HH:00`.
pub fn format_hour_label(hour: u32) -> String {
    format!("{hour:02}:00")
}

/// A fraction as a one-decimal percentage without the `%`.
pub fn format_share_percent(fraction: f64) -> String {
    if !fraction.is_finite() {
        return "0.0".to_owned();
    }
    js::to_fixed(fraction * 100.0, 1)
}

/// A fraction as `12.3%`, a dash when it is missing.
pub fn format_percent_label(value: Option<f64>) -> String {
    match value {
        Some(v) if v.is_finite() => format!("{}%", js::to_fixed(v * 100.0, 1)),
        _ => EMPTY_STAT_VALUE.to_owned(),
    }
}

/// `+12.3%`, `-4.5%` or `0.0%`.
pub fn format_signed_percent(value: f64) -> String {
    let sign = if value > 0.0 { "+" } else { "" };
    format!("{sign}{}%", js::to_fixed(value * 100.0, 1))
}

/// `123 ms`, a dash when there is no value.
pub fn fmt_ms(value: Option<f64>) -> String {
    match value {
        Some(v) => format!("{} ms", js::number(js::round(v))),
        None => EMPTY_STAT_VALUE.to_owned(),
    }
}

/// The time `value` reads as with `Date`, or the text itself when it is not
/// a date.
fn with_date(zone: &LocalZone, value: &str, format: impl FnOnce(crate::LocalParts) -> String) -> String {
    zone.parts(zone.date_parse(value)).map_or_else(|| value.to_owned(), format)
}

/// `formatDateShort`: `YYYY-MM-DD` of an ISO date text.
pub fn format_date_short(zone: &LocalZone, value: &str) -> String {
    with_date(zone, value, |p| p.date())
}

/// `formatDate`: `YYYY-MM-DD HH:mm:ss` of an ISO date text.
pub fn format_date(zone: &LocalZone, value: &str) -> String {
    with_date(zone, value, |p| format!("{} {:02}:{:02}:{:02}", p.date(), p.hour, p.minute, p.second))
}

/// `formatDateTime`: `YYYY-MM-DD HH:mm` of an ISO date text.
pub fn format_date_time(zone: &LocalZone, value: &str) -> String {
    with_date(zone, value, |p| format!("{} {:02}:{:02}", p.date(), p.hour, p.minute))
}

/// [`format_date_short`] of a time in milliseconds.
pub fn format_date_short_ms(zone: &LocalZone, ms: f64) -> String {
    zone.parts(ms).map_or_else(|| js::number(ms), |p| p.date())
}

/// [`format_date_time`] of a time in milliseconds.
pub fn format_date_time_ms(zone: &LocalZone, ms: f64) -> String {
    zone.parts(ms).map_or_else(|| js::number(ms), |p| format!("{} {:02}:{:02}", p.date(), p.hour, p.minute))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeightedSample {
    pub value: f64,
    pub weight: f64,
}

/// The value at which the running weight reaches half of the total, without
/// interpolation; `None` when nothing has weight.
pub fn weighted_median(samples: &[WeightedSample]) -> Option<f64> {
    if samples.is_empty() {
        return None;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(|a, b| js::compare(a.value, b.value));
    let total = sorted.iter().fold(0.0, |sum, s| sum + s.weight);
    if total <= 0.0 {
        return None;
    }
    let half = total / 2.0;
    let mut acc = 0.0;
    for sample in &sorted {
        acc += sample.weight;
        if acc >= half {
            return Some(sample.value);
        }
    }
    sorted.last().map(|s| s.value)
}

/// The median, the mean of the middle two for an even count.
pub fn median(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| js::compare(*a, *b));
    let mid = sorted.len() >> 1;
    if sorted.len() % 2 == 1 { Some(sorted[mid]) } else { Some((sorted[mid - 1] + sorted[mid]) / 2.0) }
}

/// The bin of `value` in a table of exclusive upper edges (`None` for the
/// open tail). A negative or non-finite value goes to the first bin.
pub fn find_bucket_index<T>(bins: &[T], upper: impl Fn(&T) -> Option<f64>, value: f64) -> usize {
    if !value.is_finite() || value < 0.0 {
        return 0;
    }
    bins.iter()
        .position(|bin| upper(bin).is_none_or(|top| value < top))
        .unwrap_or(bins.len().saturating_sub(1))
}
