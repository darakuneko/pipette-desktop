// SPDX-License-Identifier: GPL-2.0-or-later
//! The By App tab: each app's share of the keystrokes and its WPM.

use pipette_i18n::Catalog;
use pipette_stats::format::format_share_percent;
use pipette_stats::js;
use pipette_stats::locale::{self, Locale};
use pipette_stats::wpm::{compute_wpm, format_wpm};
use pipette_typing_analytics_db::NamedTotals;
use serde::Serialize;

use crate::chart::{Tooltip, TooltipRow};
use crate::color::{Color, Theme, Token, chart_series_color};
use crate::text::tr;

/// The bucket of minutes without a single app.
pub const TYPING_APP_UNKNOWN_NAME: &str = "__unknown__";

/// Apps under this share are summed into "other".
const OTHER_THRESHOLD: f64 = 0.02;

/// The most bars of the WPM chart.
const MAX_BAR_COUNT: usize = 12;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Slice {
    pub name: String,
    pub value: f64,
    pub is_unknown: bool,
    /// The unknown slice is grey; the others go round the ramp.
    pub color: Color,
    pub tooltip: Tooltip,
}

/// The pie's slices: largest first, the unknown bucket last.
pub fn app_usage_slices(catalog: &Catalog, locale: Locale, theme: Theme, rows: &[NamedTotals]) -> Vec<Slice> {
    let total = rows.iter().fold(0.0, |sum, r| sum + r.keystrokes);
    if total == 0.0 {
        return Vec::new();
    }
    // Name, keystrokes, unknown.
    let mut slices: Vec<(String, f64, bool)> = Vec::new();
    let mut other = 0.0;
    for row in rows {
        if row.name == TYPING_APP_UNKNOWN_NAME {
            slices.push((tr(catalog, "analyze.appUsage.unknown"), row.keystrokes, true));
        } else if row.keystrokes / total < OTHER_THRESHOLD {
            other += row.keystrokes;
        } else {
            slices.push((row.name.clone(), row.keystrokes, false));
        }
    }
    if other > 0.0 {
        slices.push((tr(catalog, "analyze.appUsage.other"), other, false));
    }
    slices.sort_by(|a, b| a.2.cmp(&b.2).then_with(|| js::compare(b.1, a.1)));
    let shown = slices.iter().fold(0.0, |sum, s| sum + s.1);
    let count = slices.len() as f64;
    slices
        .into_iter()
        .enumerate()
        .map(|(i, (name, value, is_unknown))| {
            let tooltip = Tooltip {
                header: Some(name.clone()),
                rows: vec![
                    TooltipRow::new(
                        tr(catalog, "analyze.appUsage.tooltipKeystrokesLabel"),
                        locale::number(locale, value),
                    ),
                    TooltipRow::new(
                        tr(catalog, "analyze.appUsage.tooltipShareLabel"),
                        format!("{}%", format_share_percent(value / shown)),
                    ),
                ],
                footer: None,
            };
            let color = if is_unknown {
                Color::Token(Token::ContentMuted)
            } else {
                Color::Hsl(chart_series_color(i as f64, count, theme))
            };
            Slice { name, value, is_unknown, color, tooltip }
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AppWpmBar {
    pub name: String,
    pub wpm: f64,
    pub keystrokes: f64,
    pub tooltip: Tooltip,
}

/// The fastest apps, leaving out those without measurable typing time.
pub fn wpm_by_app_bars(catalog: &Catalog, locale: Locale, rows: &[NamedTotals]) -> Vec<AppWpmBar> {
    let mut bars: Vec<AppWpmBar> = rows
        .iter()
        .map(|r| (r, compute_wpm(r.keystrokes, r.active_ms)))
        .filter(|(_, wpm)| *wpm > 0.0)
        .map(|(r, wpm)| AppWpmBar {
            name: r.name.clone(),
            wpm,
            keystrokes: r.keystrokes,
            tooltip: Tooltip {
                header: Some(r.name.clone()),
                rows: vec![
                    TooltipRow::new(tr(catalog, "analyze.wpmByApp.tooltipWpmLabel"), format_wpm(wpm)),
                    TooltipRow::new(
                        tr(catalog, "analyze.wpmByApp.tooltipKeystrokesLabel"),
                        locale::number(locale, r.keystrokes),
                    ),
                ],
                footer: None,
            },
        })
        .collect();
    bars.sort_by(|a, b| js::compare(b.wpm, a.wpm));
    bars.truncate(MAX_BAR_COUNT);
    bars
}
