// SPDX-License-Identifier: GPL-2.0-or-later
//! The Summary tab: today, the last seven days, the typing profile of the
//! last thirty and the goal streak.

use pipette_analyze::SummaryItem;
use pipette_analyze::bigram::snapshot_finger_map;
use pipette_analyze::filters::pane_prefs;
use pipette_analyze::profile::{ProfileInput, typing_profile, typing_profile_items};
use pipette_analyze::streak::{
    GoalPair, GoalSettings, achievement_rows, by_date, detect_goal_achievements, goal_cycle_progress,
    longest_streak, streak_goal_items,
};
use pipette_analyze::weekly::{compute_weekly_report, today_summary_items, weekly_report_items};

use super::model::{Format, Input};
use super::ports::Data;

pub struct SummaryModel {
    pub today: Vec<SummaryItem>,
    pub week: Vec<SummaryItem>,
    pub profile: Vec<SummaryItem>,
    /// `None` while the filters name apps: a streak counts every day's
    /// typing.
    pub streak: Option<Streak>,
}

pub struct Streak {
    /// The current and the longest streak; the goal's card is the editor.
    pub items: Vec<SummaryItem>,
    pub goal: GoalPair,
    /// The finished runs, newest first.
    pub achievements: Vec<pipette_analyze::streak::AchievementRow>,
}

pub fn build(input: &Input, format: &Format) -> SummaryModel {
    let Format { catalog, zone, locale, table } = format;
    let daily = input.rows.daily();
    let today = input.today.as_str();
    let stored = input.rows.stored();
    let analyze = stored.and_then(|s| s.analyze.as_ref());

    let report = compute_weekly_report(zone, daily, today);
    let snapshot = match input.rows.snapshot.as_deref() {
        Some(Data::Snapshot(Some(snapshot))) if input.snapshot_applies => Some(snapshot.as_ref()),
        _ => None,
    };
    let fingers = snapshot_finger_map(table, snapshot, Some(&pane_prefs(analyze).finger_assignments));
    let profile = typing_profile(
        zone,
        table,
        &ProfileInput {
            daily,
            today,
            bigrams: input.rows.bigrams(),
            minute_stats: input.rows.minutes(),
            fingers: &fingers,
            snapshot,
            results: stored.map_or(&[][..], |s| &s.results),
            typing_test_scopes: &input.typing_test_scopes,
            run_id_scopes: &input.run_id_scopes,
        },
    );

    let streak = (!input.app_filtered).then(|| {
        let goals = GoalSettings::from_value(analyze);
        let days = by_date(daily);
        let (history, current) = (goals.history(), goals.current());
        let progress = goal_cycle_progress(zone, &days, history, current, today);
        let longest = longest_streak(zone, &days, history, current);
        let achievements = detect_goal_achievements(zone, &days, history, current);
        Streak {
            items: streak_goal_items(catalog, &progress, longest),
            goal: current,
            achievements: achievement_rows(catalog, *locale, &achievements),
        }
    });

    SummaryModel {
        today: today_summary_items(catalog, *locale, daily, today),
        week: weekly_report_items(catalog, *locale, &report),
        profile: typing_profile_items(catalog, &profile),
        streak,
    }
}
