// SPDX-License-Identifier: GPL-2.0-or-later
//! The export and Hub upload dialog: its categories, what each needs, the
//! line describing its conditions, and the file names.

use pipette_i18n::Catalog;
use pipette_stats::LocalZone;
use serde::Serialize;

use crate::filters::{AnalyzeFilters, Granularity, IntervalViewMode, WpmViewMode};
use crate::text::{tr, tr_with};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Category {
    Summary,
    Wpm,
    Interval,
    Activity,
    ByApp,
    Heatmap,
    Ergonomics,
    Bigrams,
    Layer,
    LayoutComparison,
}

/// The categories in the dialog's order.
pub const CATEGORIES: [Category; 10] = [
    Category::Summary,
    Category::Wpm,
    Category::Interval,
    Category::Activity,
    Category::ByApp,
    Category::Heatmap,
    Category::Ergonomics,
    Category::Bigrams,
    Category::Layer,
    Category::LayoutComparison,
];

impl Category {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Summary => "summary",
            Self::Wpm => "wpm",
            Self::Interval => "interval",
            Self::Activity => "activity",
            Self::ByApp => "byApp",
            Self::Heatmap => "heatmap",
            Self::Ergonomics => "ergonomics",
            Self::Bigrams => "bigrams",
            Self::Layer => "layer",
            Self::LayoutComparison => "layoutComparison",
        }
    }

    /// Whether the category reads the keymap snapshot.
    pub fn requires_snapshot(self) -> bool {
        matches!(self, Self::Heatmap | Self::Ergonomics | Self::LayoutComparison)
    }
}

/// Whether a category can be picked. `has_target` is whether a comparison
/// layout is chosen (in the upload, at least one).
pub fn category_available(category: Category, has_snapshot: bool, has_target: bool) -> bool {
    !(category.requires_snapshot() && !has_snapshot) && (category != Category::LayoutComparison || has_target)
}

/// A file of the bundle; the interval distribution brings the durations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CsvKind {
    Summary,
    Heatmap,
    Wpm,
    Interval,
    DurationDistribution,
    Activity,
    Ergonomics,
    Layer,
    ByApp,
    Bigrams,
    LayoutComparison,
}

/// The files the picked categories export, in order.
pub fn picked_csv_kinds(
    picked: &[Category],
    has_snapshot: bool,
    has_target: bool,
    interval_view: IntervalViewMode,
) -> Vec<CsvKind> {
    const ORDER: [(Category, CsvKind); 10] = [
        (Category::Summary, CsvKind::Summary),
        (Category::Heatmap, CsvKind::Heatmap),
        (Category::Wpm, CsvKind::Wpm),
        (Category::Interval, CsvKind::Interval),
        (Category::Activity, CsvKind::Activity),
        (Category::Ergonomics, CsvKind::Ergonomics),
        (Category::Layer, CsvKind::Layer),
        (Category::ByApp, CsvKind::ByApp),
        (Category::Bigrams, CsvKind::Bigrams),
        (Category::LayoutComparison, CsvKind::LayoutComparison),
    ];
    let mut out = Vec::new();
    for (category, kind) in ORDER {
        if !picked.contains(&category) || !category_available(category, has_snapshot, has_target) {
            continue;
        }
        out.push(kind);
        if category == Category::Interval && interval_view == IntervalViewMode::Distribution {
            out.push(CsvKind::DurationDistribution);
        }
    }
    out
}

/// `yyyyMMddHHmm` in local time.
pub fn format_local_compact(zone: &LocalZone, ms: f64) -> String {
    zone.parts(ms).map_or_else(
        || "NaNNaNNaNNaNNaN".to_owned(),
        |p| format!("{:04}{:02}{:02}{:02}{:02}", p.year, p.month, p.day, p.hour, p.minute),
    )
}

/// The keyboard name as a file name part: ASCII letters, digits, `_` and
/// `-`, `keyboard` when nothing is left.
pub fn sanitize_keyboard_name(name: &str) -> String {
    let mut out = String::new();
    // A character beyond the BMP is two units in JavaScript, and runs of `_`
    // collapse, so one `_` stands for either.
    for c in name.chars() {
        let c = if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' };
        if !(c == '_' && out.ends_with('_')) {
            out.push(c);
        }
    }
    let trimmed = out.strip_prefix('_').unwrap_or(&out);
    let trimmed = trimmed.strip_suffix('_').unwrap_or(trimmed);
    if trimmed.is_empty() { "keyboard".to_owned() } else { trimmed.to_owned() }
}

/// The start of every file name: keyboard, device (a hash or `all`), range.
pub fn file_prefix(
    zone: &LocalZone,
    keyboard_name: &str,
    machine_hash_or_all: &str,
    from_ms: f64,
    to_ms: f64,
) -> String {
    format!(
        "{}_{machine_hash_or_all}_{}_{}",
        sanitize_keyboard_name(keyboard_name),
        format_local_compact(zone, from_ms),
        format_local_compact(zone, to_ms),
    )
}

/// The granularity choices and the last part of their option keys.
pub const GRANULARITY_OPTIONS: [(Granularity, &str); 14] = [
    (Granularity::Auto, "auto"),
    (Granularity::Ms(60_000.0), "min1"),
    (Granularity::Ms(300_000.0), "min5"),
    (Granularity::Ms(600_000.0), "min10"),
    (Granularity::Ms(900_000.0), "min15"),
    (Granularity::Ms(1_800_000.0), "min30"),
    (Granularity::Ms(3_600_000.0), "hour1"),
    (Granularity::Ms(10_800_000.0), "hour3"),
    (Granularity::Ms(21_600_000.0), "hour6"),
    (Granularity::Ms(43_200_000.0), "hour12"),
    (Granularity::Ms(86_400_000.0), "day1"),
    (Granularity::Ms(259_200_000.0), "day3"),
    (Granularity::Ms(604_800_000.0), "week1"),
    (Granularity::Ms(2_592_000_000.0), "month1"),
];

/// The minimum sample choices of the WPM and Activity tabs.
pub const WPM_MIN_SAMPLE_OPTIONS: [(f64, &str); 4] =
    [(30_000.0, "sec30"), (60_000.0, "min1"), (120_000.0, "min2"), (300_000.0, "min5")];

pub fn granularity_label(catalog: &Catalog, value: Granularity) -> String {
    match GRANULARITY_OPTIONS.iter().find(|(v, _)| *v == value) {
        Some((_, key)) => tr(catalog, &format!("analyze.filters.granularityOption.{key}")),
        None => match value {
            Granularity::Auto => "auto".to_owned(),
            Granularity::Ms(ms) => pipette_stats::js::number(ms),
        },
    }
}

/// The settings of a category that change its file, under the dialog's common
/// conditions. `layout_name` names a layout, its id without one.
pub fn specifics_for(
    catalog: &Catalog,
    category: Category,
    filters: &AnalyzeFilters,
    finger_override_count: usize,
    layout_name: impl Fn(&str) -> Option<String>,
) -> Vec<String> {
    let line = |label: &str, value: String| format!("{}: {value}", tr(catalog, label));
    let option = |prefix: &str, value: &str| tr(catalog, &format!("{prefix}.{value}"));
    match category {
        Category::Summary | Category::ByApp | Category::Bigrams => Vec::new(),
        Category::Heatmap => {
            let h = &filters.heatmap;
            vec![
                line(
                    "analyze.filters.normalization",
                    option("analyze.filters.normalizationOption", h.normalization.as_str()),
                ),
                line(
                    "analyze.keyHeatmap.ranking.aggregate",
                    option("analyze.keyHeatmap.ranking.aggregateOption", h.aggregate_mode.as_str()),
                ),
                line(
                    "analyze.keyHeatmap.ranking.keyGroup",
                    option("analyze.keyHeatmap.ranking.keyGroupOption", h.key_group_filter.as_str()),
                ),
                line(
                    "analyze.keyHeatmap.ranking.frequentUsedN",
                    pipette_stats::js::number(h.frequent_used_n),
                ),
            ]
        }
        Category::Wpm => {
            let mode = filters.wpm.view_mode;
            let mut out = vec![line(
                "analyze.filters.wpmViewMode",
                option("analyze.filters.wpmViewModeOption", mode.as_str()),
            )];
            if mode == WpmViewMode::TimeSeries {
                out.push(line(
                    "analyze.filters.granularity",
                    granularity_label(catalog, filters.wpm.granularity),
                ));
            }
            out
        }
        Category::Interval => {
            let mode = filters.interval.view_mode;
            let mut out = vec![line(
                "analyze.filters.intervalViewMode",
                option("analyze.filters.intervalViewModeOption", mode.as_str()),
            )];
            if mode == IntervalViewMode::TimeSeries {
                // The interval tab shares the WPM tab's granularity.
                out.push(line(
                    "analyze.filters.granularity",
                    granularity_label(catalog, filters.wpm.granularity),
                ));
            }
            out
        }
        Category::Activity => vec![line(
            "analyze.filters.activityMetric",
            option("analyze.filters.activityMetricOption", filters.activity.metric.as_str()),
        )],
        Category::Layer => vec![line(
            "analyze.filters.layerBaseLayer",
            crate::layer::layer_label(catalog, filters.layer.base_layer),
        )],
        Category::Ergonomics => {
            let value = if finger_override_count > 0 {
                tr_with(
                    catalog,
                    "analyze.export.fingerOverridesCustomized",
                    [("count", finger_override_count.into())],
                )
            } else {
                tr(catalog, "analyze.export.fingerOverridesDefault")
            };
            vec![line("analyze.export.fingerOverrides", value)]
        }
        Category::LayoutComparison => {
            let name = |id: &str| layout_name(id).unwrap_or_else(|| id.to_owned());
            let layout = &filters.layout_comparison;
            let target = layout
                .target_layout_id
                .as_deref()
                .map_or_else(|| tr(catalog, "analyze.layoutComparison.noTargetOption"), name);
            vec![
                line("analyze.layoutComparison.sourceLabel", name(&layout.source_layout_id)),
                line("analyze.layoutComparison.targetLabel", target),
            ]
        }
    }
}

/// The first name and how many more.
fn first_and_more(first: &str, count: usize) -> String {
    if count > 1 { format!("{first} +{}", count - 1) } else { first.to_owned() }
}

/// The text of the upload's comparison layout button.
pub fn target_button_label(catalog: &Catalog, selected: &[String], options: &[(String, String)]) -> String {
    let Some(first) = selected.first() else {
        return tr(catalog, "analyze.layoutComparison.noTargetOption");
    };
    let name = options.iter().find(|(id, _)| id == first).map_or(first, |(_, name)| name);
    first_and_more(name, selected.len())
}

/// The text of the upload's app data button; `offered` is how many apps the
/// range has.
pub fn app_button_label(catalog: &Catalog, selected: &[String], offered: usize) -> String {
    match selected.first() {
        None => tr(catalog, "analyze.export.appDataApps.none"),
        Some(_) if selected.len() == offered => tr(catalog, "analyze.export.appDataApps.all"),
        Some(first) => first_and_more(first, selected.len()),
    }
}
