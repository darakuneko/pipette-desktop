// SPDX-License-Identifier: GPL-2.0-or-later
//! The keypress duration histogram of the Interval tab.

use pipette_i18n::Catalog;
use pipette_stats::benchmarks::{BENCHMARK_KEYPRESS_DURATION_MS, benchmark_position};
use pipette_stats::format::fmt_ms;
use pipette_stats::js;
use pipette_stats::locale::{self, Locale};
use pipette_typing_analytics::bigram_aggregate::{DurationTotal, sd_from_sums};
use serde::Serialize;

use crate::chart::{Tooltip, TooltipRow};
use crate::color::{Hsl, Theme, chart_series_color};
use crate::text::{tr, tr_with};
use crate::{EMPTY_STAT_VALUE, SummaryItem};

/// The last part of `analyze.duration.bin.*`, by bucket.
pub const DURATION_BUCKET_BIN_IDS: [&str; 8] =
    ["lt50", "50to80", "80to110", "110to140", "140to180", "180to250", "250to400", "gt400"];

/// Every cell of a selection added up.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DurationTotals {
    pub hist: Vec<f64>,
    /// Releases with a known duration, not presses.
    pub samples: f64,
    pub sum: f64,
    pub sum_sq: f64,
}

pub fn sum_duration_totals<'a>(cells: impl IntoIterator<Item = &'a DurationTotal>) -> DurationTotals {
    let mut out = DurationTotals { hist: vec![0.0; 8], samples: 0.0, sum: 0.0, sum_sq: 0.0 };
    for cell in cells {
        for (total, count) in out.hist.iter_mut().zip(cell.hist) {
            *total += count;
        }
        out.samples += cell.count;
        out.sum += cell.sum;
        out.sum_sq += cell.sum_sq;
    }
    out
}

/// The benchmark line under a mean: `Population avg 116.3 ms · Above`.
pub(crate) fn benchmark_subline(
    catalog: &Catalog,
    population_key: &str,
    value: &str,
    position: pipette_stats::benchmarks::BenchmarkPosition,
) -> String {
    format!(
        "{} · {}",
        tr_with(catalog, population_key, [("value", value.into())]),
        tr(catalog, &position.label.key()),
    )
}

pub fn duration_items(catalog: &Catalog, locale: Locale, totals: &DurationTotals) -> Vec<SummaryItem> {
    let mean = (totals.samples > 0.0).then(|| totals.sum / totals.samples);
    let sd = sd_from_sums(totals.sum, totals.sum_sq, totals.samples);
    let benchmark = mean.and_then(|m| benchmark_position(m, BENCHMARK_KEYPRESS_DURATION_MS));
    let mut mean_item = SummaryItem::new("analyze.duration.stat.mean", fmt_ms(mean));
    mean_item.context = benchmark.map(|position| {
        benchmark_subline(
            catalog,
            "analyze.duration.stat.populationAverage",
            &js::to_fixed(BENCHMARK_KEYPRESS_DURATION_MS.mean, 1),
            position,
        )
    });
    vec![
        mean_item,
        SummaryItem::new(
            "analyze.duration.stat.sd",
            sd.map_or_else(|| EMPTY_STAT_VALUE.to_owned(), |v| fmt_ms(Some(v))),
        )
        .description("analyze.duration.stat.sdDesc"),
        SummaryItem::new("analyze.duration.stat.samples", locale::number(locale, totals.samples))
            .description("analyze.duration.stat.samplesDesc"),
    ]
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DurationBar {
    pub label: String,
    pub count: f64,
    pub color: Hsl,
    pub tooltip: Tooltip,
}

pub fn duration_bars(
    catalog: &Catalog,
    locale: Locale,
    theme: Theme,
    totals: &DurationTotals,
) -> Vec<DurationBar> {
    let count = totals.hist.len() as f64;
    totals
        .hist
        .iter()
        .zip(DURATION_BUCKET_BIN_IDS)
        .enumerate()
        .map(|(i, (&samples, id))| {
            let label = tr(catalog, &format!("analyze.duration.bin.{id}"));
            DurationBar {
                count: samples,
                color: chart_series_color(i as f64, count, theme),
                tooltip: Tooltip {
                    header: Some(label.clone()),
                    rows: vec![TooltipRow::new(
                        tr(catalog, "analyze.duration.tooltipLabel"),
                        locale::number(locale, samples),
                    )],
                    footer: None,
                },
                label,
            }
        })
        .collect()
}
