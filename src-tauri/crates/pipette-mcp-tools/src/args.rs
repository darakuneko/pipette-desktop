// SPDX-License-Identifier: GPL-2.0-or-later
//! Reading the arguments MCP clients send. The sidecar declares each tool's
//! JSON Schema, but the app checks again: a bad value is an error naming the
//! argument, never a silent default.

use pipette_analyze::streak::{parse_local_date, shift_local_date, to_local_date};
use pipette_stats::{LocalZone, RangeMs};
use serde_json::{Map, Value};

use crate::Result;

/// The arguments of a call; no arguments is an empty object.
pub(crate) type Args = Map<String, Value>;

pub(crate) fn as_args(args: &Value) -> Result<Args> {
    match args {
        Value::Null => Ok(Args::new()),
        Value::Object(map) => Ok(map.clone()),
        _ => Err("arguments must be an object".into()),
    }
}

/// The argument `name`, `None` when missing or `null`.
fn given<'a>(args: &'a Args, name: &str) -> Option<&'a Value> {
    args.get(name).filter(|v| !v.is_null())
}

pub(crate) fn optional_string(args: &Args, name: &str) -> Result<Option<String>> {
    match given(args, name) {
        None => Ok(None),
        Some(Value::String(s)) if !s.is_empty() => Ok(Some(s.clone())),
        Some(_) => Err(format!("{name} must be a non-empty string")),
    }
}

/// A whole number as JavaScript reads one (`2.0` is whole).
pub(crate) fn integer(value: &Value) -> Option<f64> {
    value.as_f64().filter(|n| n.fract() == 0.0)
}

pub(crate) fn optional_int(args: &Args, name: &str, min: i64, max: i64) -> Result<Option<i64>> {
    let Some(value) = given(args, name) else { return Ok(None) };
    match integer(value) {
        Some(n) if n >= min as f64 && n <= max as f64 => Ok(Some(n as i64)),
        _ => Err(format!("{name} must be an integer from {min} to {max}")),
    }
}

/// `name` as an integer from 0 to `max - 1`.
pub(crate) fn required_int(args: &Args, name: &str, max: i64) -> Result<i64> {
    optional_int(args, name, 0, max - 1)?.ok_or_else(|| format!("{name} is required"))
}

/// `name` as an integer from `min` to `max`.
pub(crate) fn required_int_in(args: &Args, name: &str, min: i64, max: i64) -> Result<i64> {
    optional_int(args, name, min, max)?.ok_or_else(|| format!("{name} is required"))
}

pub(crate) fn optional_bool(args: &Args, name: &str) -> Result<Option<bool>> {
    match given(args, name) {
        None => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(format!("{name} must be true or false")),
    }
}

pub(crate) fn required_bool(args: &Args, name: &str) -> Result<bool> {
    optional_bool(args, name)?.ok_or_else(|| format!("{name} is required"))
}

/// `limit`: how many entries a ranked list returns.
pub(crate) fn limit(args: &Args, fallback: i64, max: i64) -> Result<usize> {
    let limit = optional_int(args, "limit", 1, max)?.unwrap_or(fallback);
    Ok(usize::try_from(limit).unwrap_or_default())
}

const RANGE_FORMS: &str = "range must be 7d, 30d, 90d, all or {since, until}";

/// Local midnight of `YYYY-MM-DD`; `None` for anything else, including a date
/// the calendar does not have.
fn local_day_start(zone: &LocalZone, date: Option<&Value>) -> Option<f64> {
    let date = date?.as_str()?;
    let bytes = date.as_bytes();
    let shaped = bytes.len() == 10
        && bytes.iter().enumerate().all(|(i, b)| match i {
            4 | 7 => *b == b'-',
            _ => b.is_ascii_digit(),
        });
    if !shaped {
        return None;
    }
    let ms = parse_local_date(zone, date)?;
    (to_local_date(zone, ms) == date).then_some(ms)
}

/// `range`: `7d` / `30d` / `90d` / `all`, or `{since, until}` local dates
/// (both inclusive; `until` defaults to today). A preset covers whole local
/// days, today included.
pub(crate) fn range(args: &Args, zone: &LocalZone, now: f64, fallback: &str) -> Result<RangeMs> {
    let fallback = Value::from(fallback);
    match given(args, "range").unwrap_or(&fallback) {
        Value::String(preset) if preset == "all" => Ok(RangeMs::new(0.0, now)),
        Value::String(preset) => {
            let days = match preset.as_str() {
                "7d" => 7,
                "30d" => 30,
                "90d" => 90,
                _ => return Err(RANGE_FORMS.into()),
            };
            let first = shift_local_date(zone, &to_local_date(zone, now), -(days - 1));
            let from = local_day_start(zone, Some(&Value::from(first)));
            Ok(RangeMs::new(from.ok_or("range could not be resolved")?, now))
        }
        Value::Object(range) => {
            let from =
                local_day_start(zone, range.get("since")).ok_or("range.since must be a YYYY-MM-DD date")?;
            let mut to = now;
            if let Some(until) = range.get("until") {
                let start =
                    local_day_start(zone, Some(until)).ok_or("range.until must be a YYYY-MM-DD date")?;
                let next = shift_local_date(zone, &to_local_date(zone, start), 1);
                to = parse_local_date(zone, &next).map_or(now, |next| next.min(now));
            }
            if from >= to {
                return Err("range.since must be before range.until and not in the future".into());
            }
            Ok(RangeMs::new(from, to))
        }
        _ => Err(RANGE_FORMS.into()),
    }
}
