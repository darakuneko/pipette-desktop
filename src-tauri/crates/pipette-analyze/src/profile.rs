// SPDX-License-Identifier: GPL-2.0-or-later
//! The Summary tab's typing profile: speed, hand balance, same-finger
//! bigrams, fatigue, KSPC, error mix and typing style over the last thirty
//! days. A label is unknown where the sample is too thin.

use pipette_i18n::Catalog;
use pipette_keycodes::KeycodeTable;
use pipette_layout::ergonomics::HandType;
use pipette_stats::benchmarks::{self, BenchmarkPosition, benchmark_position};
use pipette_stats::kspc::{compute_kspc, format_kspc};
use pipette_stats::results::{TypingTestResult, sum_error_class_groups, typing_test_result_material_label};
use pipette_stats::wpm::{compute_wpm, format_wpm, is_wpm_qualified};
use pipette_stats::{LocalZone, RangeMs, js};
use pipette_typing_analytics_db::{DailySummary, MinuteStatsRow};
use serde::Serialize;

use crate::bigram::{BigramEntry, FingerPairs, KeycodeFingers, aggregate_finger_pairs};
use crate::duration::benchmark_subline;
use crate::snapshot::KeymapSnapshot;
use crate::streak::{filter_daily_window, shift_local_date};
use crate::text::{tr, tr_with};
use crate::typist::{
    TypistClassification, TypistFeatures, classify_typist, typist_hand_ikis_from_entries,
    typist_iki_from_entries,
};
use crate::wpm::build_hour_of_day_wpm;
use crate::{EMPTY_STAT_VALUE, SummaryItem};

/// The days every part of the profile looks at.
pub const PROFILE_WINDOW_DAYS: i64 = 30;
/// Keystrokes needed for a speed label.
pub const SPEED_MIN_KEYSTROKES: f64 = 1000.0;
const SPEED_SLOW_MAX_WPM: f64 = 30.0;
const SPEED_FAST_MIN_WPM: f64 = 50.0;
/// Pairs needed for the hand balance and same-finger labels.
pub const BIGRAM_MIN_COUNT: f64 = 1000.0;
const HAND_BALANCED_TOLERANCE: f64 = 0.05;
const SFB_LOW_RATE: f64 = 0.04;
const SFB_HIGH_RATE: f64 = 0.08;
/// Hours with enough typing needed for a fatigue label.
pub const FATIGUE_MIN_HOURS: usize = 4;
const FATIGUE_LOW_DROP_PCT: f64 = 8.0;
const FATIGUE_HIGH_DROP_PCT: f64 = 18.0;
const FATIGUE_MIN_HOUR_ACTIVE_MS: f64 = 60_000.0;

/// The window that ends on `today`: its first date, and the range the pair
/// and minute queries read (to 23:59:59 of today).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileWindow {
    pub from_date: String,
    pub range: RangeMs,
}

pub fn profile_window(zone: &LocalZone, today: &str) -> ProfileWindow {
    let from_date = shift_local_date(zone, today, -(PROFILE_WINDOW_DAYS - 1));
    let range = RangeMs::new(
        zone.date_parse(&format!("{from_date}T00:00:00")),
        zone.date_parse(&format!("{today}T23:59:59")),
    );
    ProfileWindow { from_date, range }
}

/// A classification's label.
macro_rules! label {
    ($(#[$meta:meta])* $name:ident { $($variant:ident = $text:literal,)+ }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
        pub enum $name {
            #[default]
            Unknown,
            $($variant,)+
        }

        impl $name {
            pub fn as_str(self) -> &'static str {
                match self {
                    Self::Unknown => "unknown",
                    $(Self::$variant => $text,)+
                }
            }
        }

        impl Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_str())
            }
        }
    };
}

label! { SpeedLabel { Slow = "slow", Medium = "medium", Fast = "fast", } }
label! { HandBalanceLabel { LeftBias = "leftBias", Balanced = "balanced", RightBias = "rightBias", } }
label! { SfbLabel { Low = "low", Medium = "medium", High = "high", } }
label! { FatigueLabel { Low = "low", Medium = "medium", High = "high", } }

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SpeedResult {
    /// 0 below the keystroke floor.
    pub wpm: f64,
    pub label: SpeedLabel,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HandBalanceResult {
    pub left_count: f64,
    pub right_count: f64,
    /// The left hand's share of the pairs' second keys.
    pub left_ratio: Option<f64>,
    pub label: HandBalanceLabel,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SfbResult {
    pub rate: Option<f64>,
    pub sfb_count: f64,
    pub total_count: f64,
    pub label: SfbLabel,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FatigueResult {
    /// The drop from the fastest hour to the slowest, percent.
    pub drop_pct: Option<f64>,
    pub peak_wpm: f64,
    pub lowest_wpm: f64,
    pub label: FatigueLabel,
}

pub fn classify_speed<'a>(daily: impl IntoIterator<Item = &'a DailySummary>) -> SpeedResult {
    let (keystrokes, active_ms) =
        daily.into_iter().fold((0.0, 0.0), |(k, a), d| (k + d.keystrokes, a + d.active_ms));
    if keystrokes < SPEED_MIN_KEYSTROKES {
        return SpeedResult::default();
    }
    let wpm = compute_wpm(keystrokes, active_ms);
    let label = if wpm < SPEED_SLOW_MAX_WPM {
        SpeedLabel::Slow
    } else if wpm < SPEED_FAST_MIN_WPM {
        SpeedLabel::Medium
    } else {
        SpeedLabel::Fast
    };
    SpeedResult { wpm, label }
}

pub fn classify_hand_balance_from_pairs(pairs: &FingerPairs) -> HandBalanceResult {
    let (mut left, mut right) = (0.0, 0.0);
    for (pair, total) in pairs {
        match pair.1.hand() {
            HandType::Left => left += total.count,
            HandType::Right => right += total.count,
        }
    }
    let mut out = HandBalanceResult { left_count: left, right_count: right, ..Default::default() };
    let total = left + right;
    if total < BIGRAM_MIN_COUNT {
        return out;
    }
    let ratio = left / total;
    out.left_ratio = Some(ratio);
    out.label = if ratio < 0.5 - HAND_BALANCED_TOLERANCE {
        HandBalanceLabel::RightBias
    } else if ratio > 0.5 + HAND_BALANCED_TOLERANCE {
        HandBalanceLabel::LeftBias
    } else {
        HandBalanceLabel::Balanced
    };
    out
}

pub fn classify_hand_balance(entries: &[BigramEntry], fingers: &KeycodeFingers) -> HandBalanceResult {
    classify_hand_balance_from_pairs(&aggregate_finger_pairs(entries, fingers))
}

pub fn classify_sfb_from_pairs(pairs: &FingerPairs) -> SfbResult {
    let mut out = SfbResult::default();
    for (pair, total) in pairs {
        out.total_count += total.count;
        if pair.0 == pair.1 {
            out.sfb_count += total.count;
        }
    }
    if out.total_count < BIGRAM_MIN_COUNT {
        return out;
    }
    let rate = out.sfb_count / out.total_count;
    out.rate = Some(rate);
    out.label = if rate < SFB_LOW_RATE {
        SfbLabel::Low
    } else if rate < SFB_HIGH_RATE {
        SfbLabel::Medium
    } else {
        SfbLabel::High
    };
    out
}

pub fn classify_sfb(entries: &[BigramEntry], fingers: &KeycodeFingers) -> SfbResult {
    classify_sfb_from_pairs(&aggregate_finger_pairs(entries, fingers))
}

/// Only hours with a minute of typing count, so that a short burst is neither
/// the peak nor the low.
pub fn classify_fatigue(zone: &LocalZone, rows: &[MinuteStatsRow], range: RangeMs) -> FatigueResult {
    let result = build_hour_of_day_wpm(zone, rows, range, FATIGUE_MIN_HOUR_ACTIVE_MS);
    let speeds: Vec<f64> = result
        .bins
        .iter()
        .filter(|b| is_wpm_qualified(b.keystrokes, b.active_ms, b.wpm, FATIGUE_MIN_HOUR_ACTIVE_MS))
        .map(|b| b.wpm)
        .collect();
    if speeds.len() < FATIGUE_MIN_HOURS {
        return FatigueResult::default();
    }
    let peak = speeds.iter().fold(0.0, |m, &w| if w > m { w } else { m });
    let lowest = speeds.iter().fold(0.0, |m, &w| if m == 0.0 || w < m { w } else { m });
    let mut out = FatigueResult { peak_wpm: peak, lowest_wpm: lowest, ..Default::default() };
    if peak <= 0.0 {
        return out;
    }
    let drop = ((peak - lowest) / peak) * 100.0;
    out.drop_pct = Some(drop);
    out.label = if drop < FATIGUE_LOW_DROP_PCT {
        FatigueLabel::Low
    } else if drop < FATIGUE_HIGH_DROP_PCT {
        FatigueLabel::Medium
    } else {
        FatigueLabel::High
    };
    out
}

/// What the profile cards are computed from.
pub struct ProfileInput<'a> {
    /// The keyboard's daily totals; the window is cut from them.
    pub daily: &'a [DailySummary],
    pub today: &'a str,
    /// The pairs and minutes of [`profile_window`]'s range.
    pub bigrams: &'a [BigramEntry],
    pub minute_stats: &'a [MinuteStatsRow],
    /// The fingers of the snapshot's keycodes; empty without one.
    pub fingers: &'a KeycodeFingers,
    pub snapshot: Option<&'a KeymapSnapshot>,
    /// The saved results, sanitized.
    pub results: &'a [TypingTestResult],
    pub typing_test_scopes: &'a [String],
    pub run_id_scopes: &'a [String],
}

/// The saved results the KSPC and error cells read: in the window, not romaji
/// input, and of the filtered runs and materials.
pub fn profile_window_results<'a>(zone: &LocalZone, input: &ProfileInput<'a>) -> Vec<&'a TypingTestResult> {
    let range = profile_window(zone, input.today).range;
    let next_day = zone.date_parse(&format!("{}T00:00:00", shift_local_date(zone, input.today, 1)));
    input
        .results
        .iter()
        .filter(|r| {
            let time = zone.date_parse(&r.date);
            time.is_finite()
                && !(time < range.from_ms || time >= next_day)
                && !r.romaji_input
                && (input.run_id_scopes.is_empty()
                    || r.run_id.as_ref().is_some_and(|id| !id.is_empty() && input.run_id_scopes.contains(id)))
                && (input.typing_test_scopes.is_empty()
                    || input.typing_test_scopes.contains(&typing_test_result_material_label(r)))
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct KspcResult {
    pub ratio: f64,
    pub position: Option<BenchmarkPosition>,
}

/// The error rates in percent of the target characters.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorMix {
    pub substitution_pct: f64,
    pub omission_pct: f64,
    pub insertion_pct: f64,
}

/// Every figure of the profile.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TypingProfile {
    pub speed: SpeedResult,
    pub hand_balance: HandBalanceResult,
    pub sfb: SfbResult,
    pub fatigue: FatigueResult,
    /// Total keystrokes over total characters.
    pub kspc: Option<KspcResult>,
    pub error_mix: Option<ErrorMix>,
    pub typist: TypistClassification,
}

pub fn typing_profile(zone: &LocalZone, table: &KeycodeTable, input: &ProfileInput<'_>) -> TypingProfile {
    let window = profile_window(zone, input.today);
    let daily = filter_daily_window(input.daily, &window.from_date, input.today);
    let speed = classify_speed(daily);
    let (hand_balance, sfb) = if input.fingers.is_empty() {
        (HandBalanceResult::default(), SfbResult::default())
    } else {
        let pairs: FingerPairs = aggregate_finger_pairs(input.bigrams, input.fingers);
        (classify_hand_balance_from_pairs(&pairs), classify_sfb_from_pairs(&pairs))
    };
    let fatigue = classify_fatigue(zone, input.minute_stats, window.range);

    let results = profile_window_results(zone, input);
    let (mut keystrokes, mut chars) = (0.0, 0.0);
    for r in &results {
        let (Some(k), Some(c)) = (r.kspc_keystrokes, r.kspc_chars) else { continue };
        keystrokes += k;
        chars += c;
    }
    let kspc = compute_kspc(keystrokes, chars)
        .map(|ratio| KspcResult { ratio, position: benchmark_position(ratio, benchmarks::BENCHMARK_KSPC) });
    let error_mix = sum_error_class_groups(results.iter().copied()).map(|t| ErrorMix {
        substitution_pct: (t.substitutions / t.target_chars) * 100.0,
        omission_pct: (t.omissions / t.target_chars) * 100.0,
        insertion_pct: (t.insertions / t.target_chars) * 100.0,
    });

    let hand_ikis = typist_hand_ikis_from_entries(
        table,
        input.bigrams,
        input.fingers,
        input.snapshot.and_then(|s| s.vial_protocol),
    );
    let typist = classify_typist(&TypistFeatures {
        wpm: (speed.label != SpeedLabel::Unknown).then_some(speed.wpm),
        iki_ms: typist_iki_from_entries(input.bigrams),
        left_iki_ms: hand_ikis.left_iki_ms,
        right_iki_ms: hand_ikis.right_iki_ms,
        alternation_iki_ms: hand_ikis.alternation_iki_ms,
        substitution_pct: error_mix.as_ref().map(|e| e.substitution_pct),
        omission_pct: error_mix.as_ref().map(|e| e.omission_pct),
        insertion_pct: error_mix.as_ref().map(|e| e.insertion_pct),
        kspc: kspc.as_ref().map(|k| k.ratio),
    });
    TypingProfile { speed, hand_balance, sfb, fatigue, kspc, error_mix, typist }
}

/// A label's text, or the dash and the not-enough-data line.
fn labelled(catalog: &Catalog, group: &str, label: &str) -> String {
    if label == "unknown" {
        EMPTY_STAT_VALUE.to_owned()
    } else {
        tr(catalog, &format!("analyze.summary.profile.{group}.{label}"))
    }
}

fn typist_item(catalog: &Catalog, typist: &TypistClassification) -> SummaryItem {
    let cluster =
        |part: &str, leaf: &str| tr(catalog, &format!("analyze.summary.profile.typistCluster.{part}.{leaf}"));
    let (value, context, description) = match typist {
        TypistClassification::Matched { cluster_id, basis, .. } => {
            let id = cluster_id.to_string();
            let description = if *basis == crate::typist::TypistBasis::Full {
                "analyze.summary.profile.typistClusterDesc"
            } else {
                "analyze.summary.profile.typistClusterDescNoError"
            };
            (cluster(&id, "name"), cluster(&id, "context"), description)
        }
        TypistClassification::NoMatch { reason } => {
            let part =
                if *reason == crate::typist::NoMatchReason::Ambiguous { "ambiguous" } else { "noMatch" };
            (cluster(part, "name"), cluster(part, "context"), "analyze.summary.profile.typistClusterDesc")
        }
        TypistClassification::Unknown { .. } => (
            EMPTY_STAT_VALUE.to_owned(),
            tr(catalog, "analyze.summary.profile.insufficient"),
            "analyze.summary.profile.typistClusterDesc",
        ),
    };
    SummaryItem::new("analyze.summary.profile.typistClusterLabel", value)
        .context(context)
        .description(description)
}

/// The profile's cards.
pub fn typing_profile_items(catalog: &Catalog, profile: &TypingProfile) -> Vec<SummaryItem> {
    let insufficient = || tr(catalog, "analyze.summary.profile.insufficient");
    let item = |label, value: String, context: String, description| {
        SummaryItem::new(label, value).context(context).description(description)
    };

    let speed = &profile.speed;
    let speed_context = if speed.label == SpeedLabel::Unknown {
        insufficient()
    } else {
        let mut text =
            tr_with(catalog, "analyze.summary.profile.speedContext", [("wpm", format_wpm(speed.wpm).into())]);
        if let Some(position) = benchmark_position(speed.wpm, benchmarks::BENCHMARK_WPM) {
            text.push('\n');
            text.push_str(&benchmark_subline(
                catalog,
                "analyze.benchmark.populationAverage",
                &format_wpm(benchmarks::BENCHMARK_WPM.mean),
                position,
            ));
        }
        text
    };
    let hand = &profile.hand_balance;
    let hand_context = hand.left_ratio.map_or_else(insufficient, |ratio| {
        tr_with(
            catalog,
            "analyze.summary.profile.handBalanceContext",
            [
                ("leftPct", js::to_fixed(ratio * 100.0, 1).into()),
                ("rightPct", js::to_fixed((1.0 - ratio) * 100.0, 1).into()),
            ],
        )
    });
    let sfb_context = profile.sfb.rate.map_or_else(insufficient, |rate| {
        tr_with(
            catalog,
            "analyze.summary.profile.sfbContext",
            [("pct", js::to_fixed(rate * 100.0, 2).into())],
        )
    });
    let fatigue_context = profile.fatigue.drop_pct.map_or_else(insufficient, |drop| {
        tr_with(catalog, "analyze.summary.profile.fatigueContext", [("pct", js::to_fixed(drop, 1).into())])
    });
    let mut kspc_item = SummaryItem::new(
        "analyze.summary.profile.kspcLabel",
        profile.kspc.as_ref().map_or_else(|| EMPTY_STAT_VALUE.to_owned(), |k| format_kspc(k.ratio)),
    )
    .description("analyze.summary.profile.kspcDesc");
    kspc_item.context = match &profile.kspc {
        None => Some(insufficient()),
        Some(k) => k.position.map(|position| {
            benchmark_subline(
                catalog,
                "analyze.benchmark.populationAverageKspc",
                &format_kspc(benchmarks::BENCHMARK_KSPC.mean),
                position,
            )
        }),
    };
    let errors = &profile.error_mix;
    let error_context = errors.as_ref().map_or_else(insufficient, |e| {
        tr_with(
            catalog,
            "analyze.summary.profile.errorMixContext",
            [
                ("subPct", format_kspc(e.substitution_pct).into()),
                ("subAvg", format_kspc(benchmarks::BENCHMARK_SUBSTITUTION_RATE_PCT.mean).into()),
                ("omPct", format_kspc(e.omission_pct).into()),
                ("omAvg", format_kspc(benchmarks::BENCHMARK_OMISSION_RATE_PCT.mean).into()),
                ("insPct", format_kspc(e.insertion_pct).into()),
                ("insAvg", format_kspc(benchmarks::BENCHMARK_INSERTION_RATE_PCT.mean).into()),
            ],
        )
    });
    let error_value = errors
        .as_ref()
        .map_or_else(|| EMPTY_STAT_VALUE.to_owned(), |e| format!("{}%", format_kspc(e.substitution_pct)));

    vec![
        item(
            "analyze.summary.profile.speedLabel",
            labelled(catalog, "speed", speed.label.as_str()),
            speed_context,
            "analyze.summary.profile.speedDesc",
        ),
        item(
            "analyze.summary.profile.handBalanceLabel",
            labelled(catalog, "handBalance", hand.label.as_str()),
            hand_context,
            "analyze.summary.profile.handBalanceDesc",
        ),
        item(
            "analyze.summary.profile.sfbLabel",
            labelled(catalog, "sfb", profile.sfb.label.as_str()),
            sfb_context,
            "analyze.summary.profile.sfbDesc",
        ),
        item(
            "analyze.summary.profile.fatigueLabel",
            labelled(catalog, "fatigue", profile.fatigue.label.as_str()),
            fatigue_context,
            "analyze.summary.profile.fatigueDesc",
        ),
        kspc_item,
        item(
            "analyze.summary.profile.errorMixLabel",
            error_value,
            error_context,
            "analyze.summary.profile.errorMixDesc",
        ),
        typist_item(catalog, &profile.typist),
    ]
}
