// SPDX-License-Identifier: GPL-2.0-or-later
//! What the charts share: tooltips and the number axes, with the domain and
//! ticks the web app's chart library computes.

use pipette_stats::js;
use serde::Serialize;

use crate::color::{Color, Token};

/// One `label: value` line of a tooltip; the value is shown bold.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct TooltipRow {
    pub label: String,
    pub value: String,
}

impl TooltipRow {
    pub fn new(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self { label: label.into(), value: value.into() }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Tooltip {
    pub header: Option<String>,
    pub rows: Vec<TooltipRow>,
    pub footer: Option<String>,
}

/// The population average drawn across a chart; the axis stretches to show
/// it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReferenceLine {
    pub y: f64,
    pub color: Color,
    pub label: String,
}

impl ReferenceLine {
    pub fn new(y: f64, label: String) -> Self {
        Self { y, color: Color::Token(Token::ContentMuted), label }
    }
}

/// How values are spread along an axis.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AxisScale {
    #[default]
    Linear,
    /// Base 10; the ends are above zero.
    Log,
}

/// The lowest and highest value of an axis and where its ticks are.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Axis {
    pub scale: AxisScale,
    pub min: f64,
    pub max: f64,
    pub ticks: Vec<f64>,
}

/// The ticks of a number axis unless a chart says otherwise.
pub const TICK_COUNT: i64 = 5;

/// The most ticks of an axis, however odd its ends.
pub const MAX_TICKS: usize = 100;

fn extent(values: impl IntoIterator<Item = f64>) -> Option<(f64, f64)> {
    values.into_iter().filter(|v| v.is_finite()).fold(None, |acc, v| match acc {
        None => Some((v, v)),
        Some((lo, hi)) => Some((lo.min(v), hi.max(v))),
    })
}

impl Axis {
    /// An axis from zero (or the lowest value, when negative) to nice ticks
    /// that cover `values`; `None` without a value.
    pub fn from_zero(values: impl IntoIterator<Item = f64>, allow_decimals: bool) -> Option<Self> {
        let (lo, hi) = extent(values)?;
        let (lo, hi) = (lo.min(0.0), hi.max(0.0));
        let ticks = nice_ticks(lo, hi, allow_decimals);
        let min = ticks.first().map_or(lo, |&t| js::min(lo, t));
        let max = ticks.last().map_or(hi, |&t| js::max(hi, t));
        Some(Self { scale: AxisScale::Linear, min, max, ticks })
    }

    /// An axis with the given ends; the ticks may not be round.
    pub fn fixed(min: f64, max: f64) -> Self {
        let ticks = fixed_domain_ticks(min, max, true);
        Self { scale: AxisScale::Linear, min, max, ticks }
    }

    /// A base 10 logarithmic axis over `values`, which are all above zero.
    pub fn log(values: impl IntoIterator<Item = f64>) -> Option<Self> {
        let (min, max) = extent(values)?;
        let ticks = log_ticks(min, max, TICK_COUNT as f64);
        Some(Self { scale: AxisScale::Log, min, max, ticks })
    }

    fn spread(&self, value: f64) -> f64 {
        match self.scale {
            AxisScale::Linear => value,
            AxisScale::Log => value.log10(),
        }
    }

    /// Where `value` lies, 0 at the low end and 1 at the high end; the middle
    /// when both ends are one value. A value outside the ends gives a number
    /// outside 0 to 1.
    pub fn position(&self, value: f64) -> f64 {
        let (low, high) = (self.spread(self.min), self.spread(self.max));
        if high == low { 0.5 } else { (self.spread(value) - low) / (high - low) }
    }

    /// The value at `position`, the reverse of [`Axis::position`].
    pub fn value_at(&self, position: f64) -> f64 {
        let (low, high) = (self.spread(self.min), self.spread(self.max));
        let spread = low + position * (high - low);
        match self.scale {
            AxisScale::Linear => spread,
            AxisScale::Log => 10f64.powf(spread),
        }
    }
}

/// The index of the point closest in time to `ms`, the earlier of two that are
/// as close; `None` without points. The points are in time order, as every
/// series here is.
pub fn nearest_point<T>(points: &[T], time_of: impl Fn(&T) -> f64, ms: f64) -> Option<usize> {
    let after = points.partition_point(|point| time_of(point) < ms);
    let before = after.checked_sub(1);
    match (before, points.get(after)) {
        (Some(before), Some(later)) if time_of(later) - ms < ms - time_of(&points[before]) => Some(after),
        (Some(before), _) => Some(before),
        (None, later) => later.map(|_| after),
    }
}

/// A decimal number, so that tick arithmetic does not drift.
#[derive(Debug, Clone, Copy)]
struct Decimal {
    mantissa: i128,
    exponent: i32,
}

impl Decimal {
    fn new(mantissa: i128, exponent: i32) -> Self {
        let (mut mantissa, mut exponent) = (mantissa, exponent);
        if mantissa == 0 {
            exponent = 0;
        }
        while mantissa != 0 && mantissa % 10 == 0 {
            mantissa /= 10;
            exponent += 1;
        }
        Self { mantissa, exponent }
    }

    /// The shortest decimal that reads back as `value`; zero where the value
    /// has no exact representation here.
    fn from_f64(value: f64) -> Self {
        let text = format!("{value:e}");
        let Some((digits, exponent)) = text.split_once('e') else { return Self::new(0, 0) };
        let (sign, digits) = digits.strip_prefix('-').map_or((1, digits), |d| (-1, d));
        let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
        let mantissa = format!("{whole}{fraction}").parse::<i128>().unwrap_or(0);
        let exponent = exponent.parse::<i32>().unwrap_or(0) - fraction.len() as i32;
        Self::new(sign * mantissa, exponent)
    }

    fn to_f64(self) -> f64 {
        format!("{}e{}", self.mantissa, self.exponent).parse().unwrap_or(f64::NAN)
    }

    /// Both mantissas at the smaller exponent; `None` when they are too far
    /// apart to hold.
    fn align(self, other: Self) -> Option<(i128, i128, i32)> {
        let exponent = self.exponent.min(other.exponent);
        let scale =
            |d: Self| 10i128.checked_pow(u32::try_from(d.exponent - exponent).ok()?)?.checked_mul(d.mantissa);
        Some((scale(self)?, scale(other)?, exponent))
    }

    fn add(self, other: Self) -> Self {
        match self.align(other) {
            Some((a, b, e)) => Self::new(a.saturating_add(b), e),
            None => Self::from_f64(self.to_f64() + other.to_f64()),
        }
    }

    fn sub(self, other: Self) -> Self {
        self.add(Self::new(-other.mantissa, other.exponent))
    }

    fn mul(self, factor: i128) -> Self {
        Self::new(self.mantissa.saturating_mul(factor), self.exponent)
    }

    fn less_than(self, other: Self) -> bool {
        match self.align(other) {
            Some((a, b, _)) => a < b,
            None => self.to_f64() < other.to_f64(),
        }
    }

    /// The remainder with the sign of `self`.
    fn modulo(self, step: Self) -> Self {
        match self.align(step) {
            Some((a, b, e)) if b != 0 => Self::new(a % b, e),
            _ => Self::new(0, 0),
        }
    }

    /// The quotient rounded up.
    fn ceil_div(self, step: Self) -> i128 {
        match self.align(step) {
            Some((a, b, _)) if b > 0 => a.div_euclid(b) + i128::from(a.rem_euclid(b) != 0),
            _ => (self.to_f64() / step.to_f64()).ceil() as i128,
        }
    }
}

fn digit_count(value: f64) -> i32 {
    if value == 0.0 { 1 } else { value.abs().log10().floor() as i32 + 1 }
}

/// The step at or above `rough` that is a multiple of a tenth or a twentieth
/// of its order of magnitude.
fn adaptive_step(rough: Decimal, allow_decimals: bool, correction: i128) -> Decimal {
    if rough.mantissa <= 0 {
        return Decimal::new(0, 0);
    }
    let digits = digit_count(rough.to_f64());
    // The ratio to the next power of ten, in steps of 0.05 or 0.1.
    let (scale, exponent) = if digits != 1 { (5, -2) } else { (1, -1) };
    let ratio = Decimal::new(rough.mantissa, rough.exponent - digits);
    let amended = ratio.ceil_div(Decimal::new(scale, exponent)) + correction;
    let step = Decimal::new(amended * scale, exponent + digits);
    if allow_decimals { step } else { Decimal::from_f64(step.to_f64().ceil()) }
}

/// A quarter of the span, the rough step of five ticks.
fn quarter(span: Decimal) -> Decimal {
    Decimal::new(span.mantissa.saturating_mul(25), span.exponent - 2)
}

fn step_and_ends(min: f64, max: f64, allow_decimals: bool, correction: i128) -> (Decimal, Decimal, Decimal) {
    let zero = Decimal::new(0, 0);
    let count = TICK_COUNT as i128;
    if !((max - min) / (TICK_COUNT - 1) as f64).is_finite() {
        return (zero, zero, zero);
    }
    let (lo, hi) = (Decimal::from_f64(min), Decimal::from_f64(max));
    let step = adaptive_step(quarter(hi.sub(lo)), allow_decimals, correction);
    if step.mantissa == 0 {
        return (zero, zero, zero);
    }
    let middle = if min <= 0.0 && max >= 0.0 {
        zero
    } else {
        let sum = lo.add(hi);
        let half = Decimal::new(sum.mantissa.saturating_mul(5), sum.exponent - 1);
        half.sub(half.modulo(step))
    };
    let mut below = middle.sub(lo).ceil_div(step);
    let mut up = hi.sub(middle).ceil_div(step);
    let needed = below + up + 1;
    if needed > count {
        return step_and_ends(min, max, allow_decimals, correction + 1);
    }
    if needed < count {
        if max > 0.0 {
            up += count - needed;
        } else {
            below += count - needed;
        }
    }
    (step, middle.sub(step.mul(below)), middle.add(step.mul(up)))
}

fn steps_until(start: Decimal, end: Decimal, step: Decimal) -> Vec<f64> {
    let mut at = start;
    let mut out = Vec::new();
    while at.less_than(end) && out.len() < MAX_TICKS {
        out.push(at.to_f64());
        at = at.add(step);
    }
    out
}

/// Five round ticks that cover `min` to `max` (the chart library's "auto"
/// domain).
pub fn nice_ticks(min: f64, max: f64, allow_decimals: bool) -> Vec<f64> {
    let (lo, hi) = if min > max { (max, min) } else { (min, max) };
    if !lo.is_finite() || !hi.is_finite() {
        return Vec::new();
    }
    let mut ticks = if lo == hi {
        single_value_ticks(lo, allow_decimals)
    } else {
        let (step, first, last) = step_and_ends(lo, hi, allow_decimals, 0);
        let end = last.add(Decimal::new(step.mantissa, step.exponent - 1));
        steps_until(first, end, step)
    };
    if min > max {
        ticks.reverse();
    }
    ticks
}

fn single_value_ticks(value: f64, allow_decimals: bool) -> Vec<f64> {
    let mut step = Decimal::new(1, 0);
    let mut middle = Decimal::from_f64(value);
    let integer = value.fract() == 0.0;
    if !integer && allow_decimals {
        let magnitude = value.abs();
        if magnitude < 1.0 {
            step = Decimal::new(1, digit_count(value) - 1);
            middle = step.mul((value / step.to_f64()).floor() as i128);
        } else if magnitude > 1.0 {
            middle = Decimal::from_f64(value.floor());
        }
    } else if value == 0.0 {
        middle = Decimal::new((TICK_COUNT as i128 - 1) / 2, 0);
    } else if !allow_decimals {
        middle = Decimal::from_f64(value.floor());
    }
    let half = (TICK_COUNT as i128 - 1) / 2;
    (0..TICK_COUNT as i128).map(|i| middle.add(step.mul(i - half)).to_f64()).collect()
}

/// Ticks from `min` to `max` themselves, for an axis with given ends.
pub fn fixed_domain_ticks(min: f64, max: f64, allow_decimals: bool) -> Vec<f64> {
    let (lo, hi) = if min > max { (max, min) } else { (min, max) };
    if !lo.is_finite() || !hi.is_finite() {
        return vec![min, max];
    }
    if lo == hi {
        return vec![lo];
    }
    let (start, end) = (Decimal::from_f64(lo), Decimal::from_f64(hi));
    let step = adaptive_step(quarter(end.sub(start)), allow_decimals, 0);
    let mut ticks = steps_until(start, end, step);
    ticks.truncate(MAX_TICKS - 1);
    ticks.push(hi);
    if !allow_decimals {
        ticks = ticks.into_iter().map(js::round).collect();
        let n = ticks.len();
        if n > 1 && ticks[n - 1] == ticks[n - 2] {
            ticks.pop();
        }
    }
    if min > max {
        ticks.reverse();
    }
    ticks
}

/// Evenly spaced round values within `start` to `stop` (d3's linear ticks).
fn linear_ticks(start: f64, stop: f64, count: f64) -> Vec<f64> {
    if count.is_nan() || count <= 0.0 {
        return Vec::new();
    }
    if start == stop {
        return vec![start];
    }
    fn spec(start: f64, stop: f64, count: f64) -> (f64, f64, f64) {
        let step = (stop - start) / count.max(0.0);
        let power = step.log10().floor();
        let error = step / 10f64.powf(power);
        let factor = if error >= 50f64.sqrt() {
            10.0
        } else if error >= 10f64.sqrt() {
            5.0
        } else if error >= 2f64.sqrt() {
            2.0
        } else {
            1.0
        };
        let (first, last, increment) = if power < 0.0 {
            let increment = 10f64.powf(-power) / factor;
            let mut first = js::round(start * increment);
            let mut last = js::round(stop * increment);
            if first / increment < start {
                first += 1.0;
            }
            if last / increment > stop {
                last -= 1.0;
            }
            (first, last, -increment)
        } else {
            let increment = 10f64.powf(power) * factor;
            let mut first = js::round(start / increment);
            let mut last = js::round(stop / increment);
            if first * increment < start {
                first += 1.0;
            }
            if last * increment > stop {
                last -= 1.0;
            }
            (first, last, increment)
        };
        if last < first && (0.5..2.0).contains(&count) {
            return spec(start, stop, count * 2.0);
        }
        (first, last, increment)
    }
    let (first, last, increment) = spec(start, stop, count);
    if first.is_nan() || last.is_nan() || last < first {
        return Vec::new();
    }
    let n = (last - first + 1.0) as usize;
    (0..n)
        .map(|i| {
            let at = first + i as f64;
            if increment < 0.0 { at / -increment } else { at * increment }
        })
        .collect()
}

/// The ticks of a base 10 logarithmic scale from `min` to `max`, both above
/// zero (d3's log ticks).
pub fn log_ticks(min: f64, max: f64, count: f64) -> Vec<f64> {
    if min.is_nan() || min <= 0.0 || !max.is_finite() || max < min {
        return Vec::new();
    }
    let count = count.min(MAX_TICKS as f64);
    let power = |exponent: f64| format!("1e{exponent}").parse::<f64>().unwrap_or(0.0);
    let (from, to) = (min.log10(), max.log10());
    if to - from >= count {
        let exponents = linear_ticks(from, to, (to - from).min(count));
        return exponents.into_iter().map(|e| 10f64.powf(e)).take(MAX_TICKS).collect();
    }
    let mut ticks = Vec::new();
    let mut i = from.floor();
    'decades: while i <= to.ceil() {
        for k in 1..10 {
            let k = f64::from(k);
            let tick = if i < 0.0 { k / power(-i) } else { k * power(i) };
            if tick < min {
                continue;
            }
            if tick > max {
                break 'decades;
            }
            ticks.push(tick);
        }
        i += 1.0;
    }
    if (ticks.len() as f64) * 2.0 < count {
        ticks = linear_ticks(min, max, count);
    }
    ticks.truncate(MAX_TICKS);
    ticks
}
