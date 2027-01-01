// SPDX-License-Identifier: GPL-2.0-or-later
//! The local clock of JavaScript's `Date`: the parts of a time, a time from
//! parts that carry into each other, and `Date.parse` of a local time.
//!
//! A local time the clocks jump over is read with the offset before the
//! jump, and one that happens twice is the earlier one.

use jiff::Timestamp;
use jiff::tz::{Offset, TimeZone};
use serde::Serialize;

const MS_PER_DAY: f64 = 86_400_000.0;
/// The largest distance from the epoch a `Date` can hold.
const MAX_TIME_MS: f64 = 8.64e15;

/// Inclusive-lower, exclusive-upper millisecond range.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RangeMs {
    pub from_ms: f64,
    pub to_ms: f64,
}

impl RangeMs {
    pub fn new(from_ms: f64, to_ms: f64) -> Self {
        Self { from_ms, to_ms }
    }

    pub fn contains(&self, ms: f64) -> bool {
        ms >= self.from_ms && ms < self.to_ms
    }
}

/// The local calendar date and clock time of an instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalParts {
    pub year: i64,
    /// 1 to 12.
    pub month: i64,
    pub day: i64,
    pub hour: i64,
    pub minute: i64,
    pub second: i64,
    /// 0 is Sunday.
    pub weekday: i64,
}

impl LocalParts {
    /// `YYYY-MM-DD`.
    pub fn date(&self) -> String {
        format!("{}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// A time zone to read the local clock in.
#[derive(Debug, Clone)]
pub struct LocalZone(TimeZone);

impl LocalZone {
    /// The zone JavaScript reads: `TZ` when set, otherwise the system's.
    pub fn system() -> Self {
        Self(TimeZone::system())
    }

    pub fn utc() -> Self {
        Self(TimeZone::UTC)
    }

    /// An IANA zone by name.
    pub fn named(name: &str) -> Option<Self> {
        TimeZone::get(name).ok().map(Self)
    }

    /// The local parts of `ms`, `None` where `new Date(ms)` is invalid.
    pub fn parts(&self, ms: f64) -> Option<LocalParts> {
        if !ms.is_finite() || ms.abs() > MAX_TIME_MS {
            return None;
        }
        let zoned = Timestamp::from_millisecond(ms.trunc() as i64).ok()?.to_zoned(self.0.clone());
        Some(LocalParts {
            year: i64::from(zoned.year()),
            month: i64::from(zoned.month()),
            day: i64::from(zoned.day()),
            hour: i64::from(zoned.hour()),
            minute: i64::from(zoned.minute()),
            second: i64::from(zoned.second()),
            weekday: i64::from(zoned.weekday().to_sunday_zero_offset()),
        })
    }

    /// `new Date(year, month_index, day, hour, minute).getTime()`: parts out
    /// of range carry over and a year from 0 to 99 is one of the 1900s. NaN
    /// where JavaScript gives it.
    pub fn time_ms(&self, year: i64, month_index: i64, day: i64, hour: i64, minute: i64) -> f64 {
        let year = if (0..=99).contains(&year) { 1900 + year } else { year };
        let in_reach = |n: i64| n.unsigned_abs() < 1 << 40;
        if !(in_reach(year) && in_reach(month_index) && in_reach(day) && in_reach(hour) && in_reach(minute)) {
            return f64::NAN;
        }
        let year = year + month_index.div_euclid(12);
        let month = month_index.rem_euclid(12) + 1;
        let days = days_from_civil(year, month) + day - 1;
        let local = days as f64 * MS_PER_DAY + hour as f64 * 3_600_000.0 + minute as f64 * 60_000.0;
        self.local_to_ms(local)
    }

    /// The local midnight that starts the day of `ms`.
    pub fn day_start_ms(&self, ms: f64) -> f64 {
        match self.parts(ms) {
            Some(p) => self.time_ms(p.year, p.month - 1, p.day, 0, 0),
            None => f64::NAN,
        }
    }

    /// The instant at which the local clock reads `local` (the clock as
    /// milliseconds from 1970-01-01T00:00).
    fn local_to_ms(&self, local: f64) -> f64 {
        if !local.is_finite() || local.abs() > MAX_TIME_MS + MS_PER_DAY {
            return f64::NAN;
        }
        let Ok(as_utc) = Timestamp::from_millisecond(local as i64) else { return f64::NAN };
        let datetime = Offset::UTC.to_datetime(as_utc);
        match self.0.to_ambiguous_timestamp(datetime).compatible() {
            Ok(instant) => {
                let ms = instant.as_millisecond() as f64;
                if ms.abs() <= MAX_TIME_MS { ms } else { f64::NAN }
            }
            Err(_) => f64::NAN,
        }
    }

    /// `new Date(text).getTime()` for the ECMAScript date time forms, NaN
    /// for other text. A date-time without an offset is local time, a date
    /// alone is UTC.
    pub fn date_parse(&self, text: &str) -> f64 {
        let Some(ms) = pipette_time::parse_date_time_string(text) else { return f64::NAN };
        let local = text.split_once('T').is_some_and(|(_, time)| !time.contains(['Z', '+', '-']));
        if local { self.local_to_ms(ms as f64) } else { ms as f64 }
    }
}

/// The numbers of `^(\d{4})-(\d{2})-(\d{2})$`.
pub fn date_parts(date: &str) -> Option<(i64, i64, i64)> {
    let bytes = date.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let number = |from: usize, to: usize| {
        let digits = &bytes[from..to];
        digits
            .iter()
            .all(u8::is_ascii_digit)
            .then(|| digits.iter().fold(0, |n, d| n * 10 + i64::from(d - b'0')))
    };
    Some((number(0, 4)?, number(5, 7)?, number(8, 10)?))
}

/// Days from 1970-01-01 to the first of `month` (1 to 12) of `year`
/// (Howard Hinnant's `days_from_civil`).
fn days_from_civil(year: i64, month: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year.rem_euclid(400);
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}
