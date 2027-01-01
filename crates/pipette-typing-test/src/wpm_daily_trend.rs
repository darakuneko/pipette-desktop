// SPDX-License-Identifier: GPL-2.0-or-later
//! Best, worst and average WPM per local day.

use indexmap::IndexMap;
use pipette_stats::LocalZone;
use pipette_stats::bucket::{DAY_MS, snap_bucket_start_local};

use crate::js;
use crate::results::TypingTestResult;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DailyWpmPoint {
    /// Local midnight of the day.
    pub day_start_ms: f64,
    pub best: f64,
    pub worst: f64,
    /// To one decimal.
    pub avg: f64,
    pub count: usize,
}

/// The days with results, oldest first. A result without a readable date is
/// left out.
pub fn aggregate_wpm_by_day(results: &[TypingTestResult], zone: &LocalZone) -> Vec<DailyWpmPoint> {
    let mut by_day: IndexMap<u64, Vec<f64>> = IndexMap::new();
    for result in results {
        let Some(ms) = result.date_ms() else { continue };
        let day = snap_bucket_start_local(zone, ms, DAY_MS);
        by_day.entry(day.to_bits()).or_default().push(result.wpm());
    }
    let mut points: Vec<DailyWpmPoint> = by_day
        .into_iter()
        .map(|(day, wpms)| DailyWpmPoint {
            day_start_ms: f64::from_bits(day),
            best: wpms.iter().copied().fold(f64::NEG_INFINITY, js::max),
            worst: wpms.iter().copied().fold(f64::INFINITY, js::min),
            avg: js::round((wpms.iter().fold(0.0, |a, b| a + b) / wpms.len() as f64) * 10.0) / 10.0,
            count: wpms.len(),
        })
        .collect();
    points.sort_by(|a, b| a.day_start_ms.total_cmp(&b.day_start_ms));
    points
}
