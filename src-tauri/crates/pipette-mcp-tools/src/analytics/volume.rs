// SPDX-License-Identifier: GPL-2.0-or-later
//! The analytics over typing volume and speed: the summary, the WPM trend,
//! the weekly report, the streak goal, the typing profile and the rollover
//! rate. Aggregates only: sessions come out as a count and durations, never
//! one by one.

use pipette_analyze::bigram::{ALL_PAIRS_LIMIT, BigramEntry, aggregate_finger_pairs, snapshot_finger_map};
use pipette_analyze::error_proxy::build_bks_rate_buckets;
use pipette_analyze::profile::{
    PROFILE_WINDOW_DAYS, classify_fatigue, classify_hand_balance_from_pairs, classify_sfb_from_pairs,
    classify_speed, profile_window,
};
use pipette_analyze::rollover::overall_rollover_ratio;
use pipette_analyze::sessions::build_session_histogram;
use pipette_analyze::streak::{
    GoalPair, GoalSettings, by_date, detect_goal_achievements, filter_daily_window, goal_cycle_progress,
    longest_streak, parse_local_date, to_local_date,
};
use pipette_analyze::weekly::{WeeklyDelta, WeeklyTotals, compute_weekly_report};
use pipette_stats::bucket::{WEEK_MS, pick_bucket_ms, snap_bucket_start_local};
use pipette_stats::wpm::compute_wpm;
use pipette_typing_analytics::bigram_aggregate::{aggregate_pair_totals, rank_by_count};
use pipette_typing_analytics_db::{DailySummary, Gram, TypingAnalyticsDb};
use serde_json::{Value, json};

use super::{Devices, Period, unfiltered};
use crate::json::{num, opt, round};
use crate::{McpTools, Result};

/// At most this many points; a longer daily trend asks for weeks.
const TREND_MAX_POINTS: usize = 120;
/// The most recent achievements listed.
const ACHIEVEMENTS_SHOWN: usize = 5;
/// The bucket points of the Backspace share.
const BUCKET_POINTS: f64 = 40.0;
const MINUTE_MS: f64 = 60_000.0;

fn daily(db: &TypingAnalyticsDb, uid: &str, hash: Option<&str>) -> Result<Vec<DailySummary>> {
    db.daily_summaries(uid, hash, &unfiltered()).map_err(|e| e.to_string())
}

/// The bigrams of a window, ranked by count.
pub(super) fn top_bigrams(
    db: &TypingAnalyticsDb,
    uid: &str,
    hash: Option<&str>,
    from_ms: f64,
    to_ms: f64,
) -> Result<(Vec<BigramEntry>, bool)> {
    let rows = db
        .ngram_minutes_in_range(Gram::Bigram, uid, hash, from_ms, to_ms, &unfiltered())
        .map_err(|e| e.to_string())?;
    let totals = aggregate_pair_totals(&rows);
    let truncated = totals.len() as f64 > ALL_PAIRS_LIMIT;
    let entries = rank_by_count(&totals, ALL_PAIRS_LIMIT);
    Ok((entries.iter().filter_map(BigramEntry::from_value).collect(), truncated))
}

struct Totals {
    keystrokes: f64,
    active_ms: f64,
    active_days: u32,
}

fn totals<'a>(daily: impl IntoIterator<Item = &'a DailySummary>) -> Totals {
    let mut out = Totals { keystrokes: 0.0, active_ms: 0.0, active_days: 0 };
    for day in daily {
        out.keystrokes += day.keystrokes;
        out.active_ms += day.active_ms;
        if day.keystrokes > 0.0 {
            out.active_days += 1;
        }
    }
    out
}

fn week_totals(totals: &WeeklyTotals, wpm: f64) -> Value {
    json!({
        "keystrokes": num(totals.keystrokes),
        "activeMs": num(totals.active_ms),
        "activeDays": num(totals.active_days),
        "wpm": round(Some(wpm), 1),
    })
}

fn delta(delta: &WeeklyDelta) -> Value {
    json!({ "changePct": round(delta.change_pct, 1), "trend": delta.trend })
}

fn goal(goal: GoalPair) -> Value {
    json!({ "days": num(goal.days), "keystrokes": num(goal.keystrokes) })
}

impl McpTools {
    /// The daily rows whose local date falls in the period.
    fn days_of<'a>(&self, daily: &'a [DailySummary], period: &Period) -> Vec<&'a DailySummary> {
        let from = to_local_date(&self.zone, period.range.from_ms);
        let to = to_local_date(&self.zone, period.range.to_ms - 1.0);
        filter_daily_window(daily, &from, &to)
    }

    pub(crate) async fn typing_summary(&self, args: &Value) -> Result<Value> {
        let period = self.period(args, "30d")?;
        let (uid, devices, range) = (period.uid.clone(), period.devices, period.range);
        let (days, peaks, sessions, bks, minutes) = self
            .analytics(move |db, own| {
                let hash = devices.hash(own);
                let (from, to) = (range.from_ms, range.to_ms);
                let text = |e: pipette_typing_analytics_db::Error| e.to_string();
                Ok((
                    daily(db, &uid, hash)?,
                    db.peak_records(&uid, hash, from, to, &unfiltered()).map_err(text)?,
                    db.sessions_in_range(&uid, hash, from, to).map_err(text)?,
                    db.backspace_minutes(&uid, hash, from, to, &unfiltered()).map_err(text)?,
                    db.minute_stats_in_range(&uid, hash, from, to, &unfiltered()).map_err(text)?,
                ))
            })
            .await?;
        let sum = totals(self.days_of(&days, &period));
        let sessions = build_session_histogram(&sessions).summary;
        let bucket = pick_bucket_ms(range.from_ms, range.to_ms, BUCKET_POINTS);
        let bks = build_bks_rate_buckets(&self.zone, &bks, &minutes, range, bucket).summary;
        Ok(period.describe(json!({
            "keystrokes": num(sum.keystrokes),
            "activeMinutes": round(Some(sum.active_ms / MINUTE_MS), 1),
            "activeDays": sum.active_days,
            "wpm": round(Some(compute_wpm(sum.keystrokes, sum.active_ms)), 1),
            "backspacePercent": round(bks.overall_bks_percent, 2),
            "sessions": {
                "count": num(sessions.session_count),
                "totalMinutes": round(Some(sessions.total_duration_ms / MINUTE_MS), 1),
                "averageMinutes": round(sessions.mean_duration_ms.map(|ms| ms / MINUTE_MS), 1),
            },
            "peaks": {
                "peakWpm": round(peaks.peak_wpm.as_ref().map(|p| p.value), 1),
                "peakKeystrokesPerMinute": opt(peaks.peak_keystrokes_per_min.as_ref().map(|p| p.value)),
                "peakKeystrokesPerDay": peaks.peak_keystrokes_per_day.as_ref()
                    .map(|p| json!({ "keystrokes": num(p.value), "date": p.day })),
                "longestSessionMinutes": round(peaks.longest_session.as_ref().map(|s| s.duration_ms / MINUTE_MS), 1),
            },
        })))
    }

    /// The Monday on or before `date`, as the weekly buckets of the charts
    /// start.
    fn week_start(&self, date: &str) -> String {
        parse_local_date(&self.zone, date).map_or_else(
            || date.to_owned(),
            |ms| to_local_date(&self.zone, snap_bucket_start_local(&self.zone, ms, WEEK_MS)),
        )
    }

    pub(crate) async fn wpm_trend(&self, args: &Value) -> Result<Value> {
        let period = self.period(args, "90d")?;
        let granularity = match period.args.get("granularity").filter(|v| !v.is_null()) {
            None => "day",
            Some(v) if v == "day" => "day",
            Some(v) if v == "week" => "week",
            Some(_) => return Err("granularity must be day or week".into()),
        };
        let (uid, devices) = (period.uid.clone(), period.devices);
        let days = self.analytics(move |db, own| daily(db, &uid, devices.hash(own))).await?;
        let mut buckets = std::collections::BTreeMap::<String, Vec<&DailySummary>>::new();
        for day in self.days_of(&days, &period) {
            let Some(date) = day.date.as_deref() else { continue };
            let key = if granularity == "week" { self.week_start(date) } else { date.to_owned() };
            buckets.entry(key).or_default().push(day);
        }
        let points: Vec<Value> = buckets
            .into_iter()
            .filter_map(|(start, rows)| {
                let sum = totals(rows);
                (sum.keystrokes > 0.0).then(|| {
                    let wpm = compute_wpm(sum.keystrokes, sum.active_ms);
                    json!({ "start": start, "keystrokes": num(sum.keystrokes), "wpm": round(Some(wpm), 1) })
                })
            })
            .collect();
        let shown = points.len().saturating_sub(TREND_MAX_POINTS);
        Ok(period.describe(json!({
            "granularity": granularity,
            "truncated": points.len() > TREND_MAX_POINTS,
            "points": &points[shown..],
        })))
    }

    pub(crate) async fn weekly_report(&self, args: &Value) -> Result<Value> {
        let (uid, devices) = self.uid_and_devices(args)?;
        let asked = uid.clone();
        let days = self.analytics(move |db, own| daily(db, &asked, devices.hash(own))).await?;
        let report = compute_weekly_report(&self.zone, &days, &to_local_date(&self.zone, self.now()));
        Ok(json!({
            "uid": uid,
            "deviceScope": devices.name(),
            "current": week_totals(&report.current, report.current_wpm),
            "previous": week_totals(&report.previous, report.previous_wpm),
            "keystrokes": delta(&report.keystrokes_delta),
            "wpm": delta(&report.wpm_delta),
            "activeDays": delta(&report.active_days_delta),
        }))
    }

    pub(crate) async fn streak_goal(&self, args: &Value) -> Result<Value> {
        let (uid, devices) = self.uid_and_devices(args)?;
        let asked = uid.clone();
        let days = self.analytics(move |db, own| daily(db, &asked, devices.hash(own))).await?;
        let settings = self.settings(&uid)?;
        let settings = GoalSettings::from_value(settings.get("analyze"));
        let (current, history) = (settings.current(), settings.history());
        let map = by_date(&days);
        let today = to_local_date(&self.zone, self.now());
        let achievements = detect_goal_achievements(&self.zone, &map, history, current);
        let cycle = goal_cycle_progress(&self.zone, &map, history, current, &today);
        let recent = achievements.len().saturating_sub(ACHIEVEMENTS_SHOWN);
        Ok(json!({
            "uid": uid,
            "deviceScope": devices.name(),
            "goal": goal(current),
            "currentCycle": { "current": cycle.current, "goalDays": num(cycle.goal_days) },
            "longestStreakDays": longest_streak(&self.zone, &map, history, current),
            "achievementCount": achievements.len(),
            "recentAchievements": achievements[recent..].iter().map(|a| json!({
                "startDate": a.start_date,
                "endDate": a.end_date,
                "consecutiveDays": a.consecutive_days,
                "keystrokesTotal": num(a.keystrokes_total),
                "averagePerDay": num(a.average_per_day),
                "goal": goal(a.goal),
            })).collect::<Vec<_>>(),
        }))
    }

    pub(crate) async fn typing_profile(&self, args: &Value) -> Result<Value> {
        let (uid, devices) = self.uid_and_devices(args)?;
        let today = to_local_date(&self.zone, self.now());
        let window = profile_window(&self.zone, &today);
        let range = window.range;
        let asked = uid.clone();
        let (days, bigrams, minutes) = self
            .analytics(move |db, own| {
                let hash = devices.hash(own);
                let minutes = db
                    .minute_stats_in_range(&asked, hash, range.from_ms, range.to_ms, &unfiltered())
                    .map_err(|e| e.to_string())?;
                let (bigrams, _) = top_bigrams(db, &asked, hash, range.from_ms, range.to_ms)?;
                Ok((daily(db, &asked, hash)?, bigrams, minutes))
            })
            .await?;
        let period = Period { args: Default::default(), uid: uid.clone(), devices: Devices::All, range };
        let snapshot = self.keymap_snapshot(&period).await?;
        let overrides = self.finger_overrides(&uid)?;
        let fingers = snapshot_finger_map(&self.keycode_table(), snapshot.as_ref(), Some(&overrides));
        let pairs = aggregate_finger_pairs(&bigrams, &fingers);
        let speed = classify_speed(filter_daily_window(&days, &window.from_date, &today));
        let hand = (!fingers.is_empty()).then(|| classify_hand_balance_from_pairs(&pairs));
        let sfb = (!fingers.is_empty()).then(|| classify_sfb_from_pairs(&pairs));
        let fatigue = classify_fatigue(&self.zone, &minutes, range);
        Ok(json!({
            "uid": uid,
            "deviceScope": devices.name(),
            "windowDays": PROFILE_WINDOW_DAYS,
            "speed": { "label": speed.label, "wpm": round(Some(speed.wpm), 1) },
            "handBalance": hand.map_or_else(
                || json!({ "label": "unknown", "leftRatio": null }),
                |h| json!({ "label": h.label, "leftRatio": round(h.left_ratio, 4) }),
            ),
            "sameFingerBigrams": sfb.map_or_else(
                || json!({ "label": "unknown", "rate": null }),
                |s| json!({ "label": s.label, "rate": round(s.rate, 4) }),
            ),
            "fatigue": { "label": fatigue.label, "dropPercent": round(fatigue.drop_pct, 1) },
        }))
    }

    pub(crate) async fn rollover(&self, args: &Value) -> Result<Value> {
        let period = self.period(args, "30d")?;
        let (uid, devices, range) = (period.uid.clone(), period.devices, period.range);
        let rows = self
            .analytics(move |db, own| {
                db.rollover_minutes(&uid, devices.hash(own), range.from_ms, range.to_ms, &unfiltered())
                    .map_err(|e| e.to_string())
            })
            .await?;
        // The share of measured key-to-key transitions where the next key
        // went down before the previous one came up; null when none was
        // measured.
        Ok(period.describe(json!({
            "rolloverRatio": round(overall_rollover_ratio(&rows), 4),
            "measuredMinutes": rows.len(),
        })))
    }
}
