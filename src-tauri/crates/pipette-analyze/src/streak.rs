// SPDX-License-Identifier: GPL-2.0-or-later
//! Local calendar dates as `YYYY-MM-DD` text, and the daily keystroke goal:
//! streaks, achievements and the history of retired goals.
//!
//! The history holds each retired goal with the time it was replaced; it
//! applied to the dates before that day.

use std::collections::BTreeMap;

use indexmap::IndexMap;
use pipette_i18n::Catalog;
use pipette_js_json::{Object, Value};
use pipette_stats::locale::{self, Locale};
use pipette_stats::zone::date_parts;
use pipette_stats::{LocalZone, js};
use pipette_typing_analytics_db::DailySummary;
use serde::Serialize;

use crate::SummaryItem;
use crate::text::{tr, tr_with};

pub const DEFAULT_GOAL_KEYSTROKES: f64 = 1000.0;
pub const DEFAULT_GOAL_DAYS: f64 = 10.0;

pub fn to_local_date(zone: &LocalZone, ms: f64) -> String {
    zone.parts(ms)
        .map_or_else(|| "0NaN-NaN-NaN".to_owned(), |p| format!("{:04}-{:02}-{:02}", p.year, p.month, p.day))
}

/// The local midnight of a `YYYY-MM-DD` date.
pub fn parse_local_date(zone: &LocalZone, iso: &str) -> Option<f64> {
    let (year, month, day) = date_parts(iso)?;
    Some(zone.time_ms(year, month - 1, day, 0, 0))
}

/// `date` moved by whole calendar days; malformed text stays as it is.
pub fn shift_local_date(zone: &LocalZone, date: &str, delta_days: i64) -> String {
    let Some((year, month, day)) = date_parts(date) else { return date.to_owned() };
    let midnight = zone.time_ms(year, month - 1, day, 0, 0);
    match zone.parts(midnight) {
        Some(p) => to_local_date(zone, zone.time_ms(p.year, p.month - 1, p.day + delta_days, 0, 0)),
        None => date.to_owned(),
    }
}

/// `YYYY-MM` of the local day of `ms`.
pub fn to_local_month(zone: &LocalZone, ms: f64) -> String {
    zone.parts(ms).map_or_else(|| "0NaN-NaN".to_owned(), |p| format!("{:04}-{:02}", p.year, p.month))
}

/// A `YYYY-MM` moved by whole months; malformed text stays as it is.
pub fn shift_local_month(zone: &LocalZone, month: &str, delta_months: i64) -> String {
    match crate::calendar::parse_month(month) {
        Some((year, m)) => to_local_month(zone, zone.time_ms(year, m - 1 + delta_months, 1, 0, 0)),
        None => month.to_owned(),
    }
}

/// The days from one date to another, both counted.
pub fn days_between(zone: &LocalZone, a: &str, b: &str) -> f64 {
    let (Some(a), Some(b)) = (parse_local_date(zone, a), parse_local_date(zone, b)) else { return 0.0 };
    js::round((a - b).abs() / 86_400_000.0) + 1.0
}

/// The daily keystrokes by date, in date order.
pub type DailyKeystrokes = BTreeMap<String, f64>;

pub fn by_date(daily: &[DailySummary]) -> DailyKeystrokes {
    let mut map: IndexMap<&str, f64> = IndexMap::new();
    for row in daily {
        // A row without a date is a minute SQLite cannot place on a day.
        *map.entry(row.date.as_deref().unwrap_or("null")).or_insert(0.0) += row.keystrokes;
    }
    map.into_iter().map(|(date, keys)| (date.to_owned(), keys)).collect()
}

/// The rows of the dates from `from` to `to`.
pub fn filter_daily_window<'a>(daily: &'a [DailySummary], from: &str, to: &str) -> Vec<&'a DailySummary> {
    daily.iter().filter(|d| d.date.as_deref().is_some_and(|d| d >= from && d <= to)).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct GoalPair {
    pub days: f64,
    pub keystrokes: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalHistoryEntry {
    pub days: f64,
    pub keystrokes: f64,
    /// When the goal was replaced, an ISO time.
    pub effective_from: String,
}

/// The goal that applied on `date`: the earliest retired one replaced after
/// it, otherwise the current one.
pub fn resolve_goal_at(
    zone: &LocalZone,
    history: &[GoalHistoryEntry],
    current: GoalPair,
    date: &str,
) -> GoalPair {
    let mut best: Option<(&GoalHistoryEntry, f64)> = None;
    for entry in history {
        let time = zone.date_parse(&entry.effective_from);
        if !time.is_finite() || to_local_date(zone, time).as_str() <= date {
            continue;
        }
        if best.is_none_or(|(_, t)| time < t) {
            best = Some((entry, time));
        }
    }
    best.map_or(current, |(e, _)| GoalPair { days: e.days, keystrokes: e.keystrokes })
}

fn same_goal(a: GoalPair, b: GoalPair) -> bool {
    a.days == b.days && a.keystrokes == b.keystrokes
}

/// The most consecutive days that met their goal.
pub fn longest_streak(
    zone: &LocalZone,
    map: &DailyKeystrokes,
    history: &[GoalHistoryEntry],
    current: GoalPair,
) -> u32 {
    let (mut longest, mut run) = (0, 0);
    let mut previous: Option<&String> = None;
    for (date, &keys) in map {
        let goal = resolve_goal_at(zone, history, current, date);
        if keys < goal.keystrokes {
            run = 0;
            previous = Some(date);
            continue;
        }
        let follows = previous.is_some_and(|p| shift_local_date(zone, p, 1) == *date);
        run = if follows { run + 1 } else { 1 };
        longest = longest.max(run);
        previous = Some(date);
    }
    longest
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalAchievement {
    pub start_date: String,
    pub end_date: String,
    pub consecutive_days: u32,
    pub keystrokes_total: f64,
    pub average_per_day: f64,
    pub goal: GoalPair,
}

/// The finished runs of goal-met days, oldest first. A miss, a missing day or
/// a change of goal starts over.
pub fn detect_goal_achievements(
    zone: &LocalZone,
    map: &DailyKeystrokes,
    history: &[GoalHistoryEntry],
    current: GoalPair,
) -> Vec<GoalAchievement> {
    let mut out = Vec::new();
    // Start, length, keystrokes and goal of the run under way.
    let mut run: Option<(String, u32, f64, GoalPair)> = None;
    let mut previous: Option<&String> = None;
    for (date, &keys) in map {
        let goal = resolve_goal_at(zone, history, current, date);
        let met = keys >= goal.keystrokes;
        let broken = previous.is_some_and(|p| shift_local_date(zone, p, 1) != *date);
        let changed = run.as_ref().is_some_and(|r| !same_goal(goal, r.3));
        if !met || broken || changed {
            run = None;
        }
        if met {
            let (start, length, total, run_goal) = run.get_or_insert_with(|| (date.clone(), 0, 0.0, goal));
            *length += 1;
            *total += keys;
            if f64::from(*length) >= run_goal.days {
                out.push(GoalAchievement {
                    start_date: start.clone(),
                    end_date: date.clone(),
                    consecutive_days: *length,
                    keystrokes_total: *total,
                    average_per_day: js::round(*total / f64::from(*length)),
                    goal: *run_goal,
                });
                run = None;
            }
        }
        previous = Some(date);
    }
    out
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalCycleProgress {
    pub current: u32,
    /// The days of the run's goal, or of the current goal without a run.
    pub goal_days: f64,
}

/// The unfinished run up to `today`; it lapses when the last met day is
/// older than yesterday.
pub fn goal_cycle_progress(
    zone: &LocalZone,
    map: &DailyKeystrokes,
    history: &[GoalHistoryEntry],
    current: GoalPair,
    today: &str,
) -> GoalCycleProgress {
    let mut length = 0;
    let mut run_goal: Option<GoalPair> = None;
    let mut previous: Option<&String> = None;
    for (date, &keys) in map.iter().filter(|(d, _)| d.as_str() <= today) {
        let goal = resolve_goal_at(zone, history, current, date);
        let met = keys >= goal.keystrokes;
        let broken = previous.is_some_and(|p| shift_local_date(zone, p, 1) != *date);
        let changed = run_goal.is_some_and(|g| !same_goal(goal, g));
        if !met || broken || changed {
            length = 0;
            run_goal = None;
        }
        if met {
            let goal = *run_goal.get_or_insert(goal);
            length += 1;
            if f64::from(length) >= goal.days {
                length = 0;
                run_goal = None;
            }
        }
        previous = Some(date);
    }
    let yesterday = shift_local_date(zone, today, -1);
    if length > 0 && previous.is_none_or(|p| p != today && *p != yesterday) {
        length = 0;
        run_goal = None;
    }
    GoalCycleProgress { current: length, goal_days: run_goal.map_or(current.days, |g| g.days) }
}

/// The goal part of the `analyze` settings.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GoalSettings {
    pub goal_days: Option<f64>,
    pub goal_keystrokes: Option<f64>,
    pub goal_history: Option<Vec<GoalHistoryEntry>>,
}

impl GoalSettings {
    pub fn from_value(analyze: Option<&Value>) -> Self {
        let o = analyze.and_then(Value::as_object);
        let number = |o: &Object, key: &str| match o.get(key) {
            Some(Value::Number(n)) => Some(*n),
            _ => None,
        };
        let history = match o.and_then(|o| o.get("goalHistory")) {
            Some(Value::Array(items)) => Some(
                items
                    .iter()
                    .filter_map(Value::as_object)
                    .filter_map(|e| {
                        Some(GoalHistoryEntry {
                            days: number(e, "days")?,
                            keystrokes: number(e, "keystrokes")?,
                            effective_from: e.get("effectiveFrom")?.as_str()?.to_owned(),
                        })
                    })
                    .collect(),
            ),
            _ => None,
        };
        Self {
            goal_days: o.and_then(|o| number(o, "goalDays")),
            goal_keystrokes: o.and_then(|o| number(o, "goalKeystrokes")),
            goal_history: history,
        }
    }

    pub fn current(&self) -> GoalPair {
        GoalPair {
            days: self.goal_days.unwrap_or(DEFAULT_GOAL_DAYS),
            keystrokes: self.goal_keystrokes.unwrap_or(DEFAULT_GOAL_KEYSTROKES),
        }
    }

    pub fn history(&self) -> &[GoalHistoryEntry] {
        self.goal_history.as_deref().unwrap_or_default()
    }

    /// The `analyze` patch that changes the goal to `next` at the ISO time
    /// `now_iso`, over the `analyze` settings as they are stored at that
    /// moment; `None` when the goal does not change. The stored history is
    /// carried whole, entries this version cannot read included, and a goal
    /// already retired that day is not retired again. A goal number that
    /// stays is kept as it is stored.
    pub fn patch(analyze: Option<&Value>, zone: &LocalZone, next: GoalPair, now_iso: &str) -> Option<Value> {
        let previous = Self::from_value(analyze).current();
        if same_goal(previous, next) {
            return None;
        }
        let stored = analyze.and_then(Value::as_object);
        let mut history = match stored.and_then(|o| o.get("goalHistory")) {
            Some(Value::Array(items)) => items.clone(),
            _ => Vec::new(),
        };
        let today = to_local_date(zone, zone.date_parse(now_iso));
        let retired_today = history
            .last()
            .and_then(|e| e.as_object()?.get("effectiveFrom")?.as_str())
            .is_some_and(|at| to_local_date(zone, zone.date_parse(at)) == today);
        if !retired_today {
            let mut entry = Object::new();
            entry.insert("days", Value::Number(previous.days));
            entry.insert("keystrokes", Value::Number(previous.keystrokes));
            entry.insert("effectiveFrom", Value::from(now_iso));
            history.push(entry.into());
        }
        let number = |key: &str, previous: f64, next: f64| match stored.and_then(|o| o.get(key)) {
            Some(value) if previous == next => value.clone(),
            _ => Value::Number(next),
        };
        let mut out = Object::new();
        out.insert("goalDays", number("goalDays", previous.days, next.days));
        out.insert("goalKeystrokes", number("goalKeystrokes", previous.keystrokes, next.keystrokes));
        out.insert("goalHistory", Value::Array(history));
        Some(out.into())
    }
}

/// The streak and goal cards. The third card is the goal editor, so its value
/// is empty.
pub fn streak_goal_items(catalog: &Catalog, progress: &GoalCycleProgress, longest: u32) -> Vec<SummaryItem> {
    let percent = if progress.goal_days > 0.0 {
        js::round((f64::from(progress.current) / progress.goal_days) * 100.0)
    } else {
        0.0
    };
    let current = tr_with(
        catalog,
        "analyze.streakGoal.currentValue",
        [("current", f64::from(progress.current).into()), ("goalDays", progress.goal_days.into())],
    );
    let mut current_item = SummaryItem::new("analyze.streakGoal.currentStreakLabel", current)
        .description("analyze.streakGoal.currentStreakDesc");
    current_item.unit = Some(format!("{}%", js::number(percent)));
    let mut longest_item = SummaryItem::new("analyze.streakGoal.longestStreakLabel", longest.to_string());
    longest_item.unit = Some(tr(catalog, "analyze.streakGoal.daysUnit"));
    vec![current_item, longest_item, SummaryItem::new("analyze.streakGoal.goalLabel", "")]
}

/// A row of the achievements table.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AchievementRow {
    pub period: String,
    pub goal: String,
    pub days: String,
    pub total: String,
    pub average: String,
}

/// The achievements table, newest first.
pub fn achievement_rows(
    catalog: &Catalog,
    locale: Locale,
    achievements: &[GoalAchievement],
) -> Vec<AchievementRow> {
    achievements
        .iter()
        .rev()
        .map(|a| AchievementRow {
            period: tr_with(
                catalog,
                "analyze.streakGoal.historyPeriod",
                [("start", a.start_date.as_str().into()), ("end", a.end_date.as_str().into())],
            ),
            goal: tr_with(
                catalog,
                "analyze.streakGoal.historyGoal",
                [
                    ("days", a.goal.days.into()),
                    ("keystrokes", locale::number(locale, a.goal.keystrokes).into()),
                ],
            ),
            days: a.consecutive_days.to_string(),
            total: locale::number(locale, a.keystrokes_total),
            average: locale::number(locale, a.average_per_day),
        })
        .collect()
}

/// A typed goal number: its leading whole number, as `parseInt` reads it,
/// when it reaches `min`.
pub fn parse_goal_input(text: &str, min: f64) -> Option<f64> {
    let text = text.trim_start_matches(|c: char| c.is_whitespace() && c != '\u{85}' || c == '\u{feff}');
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, text.strip_prefix('+').unwrap_or(text)),
    };
    let end = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
    let value = sign * digits[..end].parse::<f64>().ok()?;
    (value.is_finite() && value >= min).then_some(value)
}
