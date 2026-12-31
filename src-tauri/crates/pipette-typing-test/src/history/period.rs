// SPDX-License-Identifier: GPL-2.0-or-later
//! The rolling period of the History view, in calendar weeks, months and
//! years before now.

use pipette_stats::LocalZone;

use crate::config::string_enum;
use crate::results::TypingTestResult;

string_enum!(PeriodFilter {
    Week => "1w",
    Month => "1m",
    Quarter => "3m",
    Year => "1y",
    All => "all",
});

pub const DEFAULT_PERIOD_FILTER: PeriodFilter = PeriodFilter::Month;

/// The oldest time of the period, or `None` without a limit. A day past the
/// end of its month runs on into the next one (31 March less a month is 3
/// March), and the time of day stays.
pub fn cutoff_for_period(period: PeriodFilter, now_ms: f64, zone: &LocalZone) -> Option<f64> {
    let (years, months, days) = match period {
        PeriodFilter::Week => (0, 0, 7),
        PeriodFilter::Month => (0, 1, 0),
        PeriodFilter::Quarter => (0, 3, 0),
        PeriodFilter::Year => (1, 0, 0),
        PeriodFilter::All => return None,
    };
    let Some(now) = zone.parts(now_ms) else { return Some(f64::NAN) };
    let minute = zone.time_ms(now.year - years, now.month - 1 - months, now.day - days, now.hour, now.minute);
    Some(minute + now.second as f64 * 1000.0 + now_ms.trunc().rem_euclid(1000.0))
}

/// The results of the period. A result without a readable date is left out
/// of every period but `All`.
pub fn filter_results_by_period(
    results: &[TypingTestResult],
    period: PeriodFilter,
    now_ms: f64,
    zone: &LocalZone,
) -> Vec<TypingTestResult> {
    let Some(cutoff) = cutoff_for_period(period, now_ms, zone) else { return results.to_vec() };
    results.iter().filter(|r| r.date_ms().is_some_and(|t| t >= cutoff)).cloned().collect()
}
