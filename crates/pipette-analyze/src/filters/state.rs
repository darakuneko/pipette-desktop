// SPDX-License-Identifier: GPL-2.0-or-later
//! The filter state, its defaults and its stored form.

use pipette_js_json::{Object, Value};

use super::*;
use crate::ergonomics::DEFAULT_LEARNING_MIN_SAMPLE;

/// How wide a trend bucket is.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Granularity {
    /// Picked from the length of the range.
    #[default]
    Auto,
    Ms(f64),
}

impl serde::Serialize for Granularity {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Auto => serializer.serialize_str("auto"),
            Self::Ms(ms) => serializer.serialize_f64(*ms),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HeatmapFilters {
    pub selected_layers: Vec<u32>,
    pub groups: Vec<Vec<u32>>,
    pub frequent_used_n: f64,
    pub aggregate_mode: AggregateMode,
    pub normalization: HeatmapNormalization,
    pub key_group_filter: KeyGroupFilter,
    pub mode: HeatmapMode,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WpmFilters {
    pub view_mode: WpmViewMode,
    pub min_active_ms: f64,
    pub granularity: Granularity,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IntervalFilters {
    pub unit: IntervalUnit,
    pub view_mode: IntervalViewMode,
    pub distribution_section: DistributionSection,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CalendarFilters {
    pub normalization: CalendarNormalization,
    pub months_to_show: u32,
    /// The last month shown, `YYYY-MM`.
    pub end_month_iso: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ActivityFilters {
    pub metric: ActivityMetric,
    pub view: ActivityView,
    pub calendar: CalendarFilters,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LayerFilters {
    pub view_mode: LayerViewMode,
    pub base_layer: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ErgonomicsFilters {
    pub view_mode: ErgonomicsViewMode,
    pub period: LearningPeriod,
    pub min_sample_keystrokes: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BigramFilters {
    pub top_limit: f64,
    pub slow_limit: f64,
    pub finger_limit: f64,
    pub pair_interval_threshold_ms: f64,
    /// 2 or 3.
    pub gram: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LayoutComparisonFilters {
    pub source_layout_id: String,
    pub target_layout_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnalyzeFilters {
    pub device_scopes: Vec<DeviceScope>,
    pub app_scopes: Vec<String>,
    pub typing_test_scopes: Vec<String>,
    pub run_id_scopes: Vec<String>,
    pub filter_dimension: FilterDimension,
    pub heatmap: HeatmapFilters,
    pub wpm: WpmFilters,
    pub interval: IntervalFilters,
    pub activity: ActivityFilters,
    pub layer: LayerFilters,
    pub ergonomics: ErgonomicsFilters,
    pub bigrams: BigramFilters,
    pub layout_comparison: LayoutComparisonFilters,
}

/// The pane whose filters a settings file holds; the second pane of the split
/// view keeps its own.
pub fn filter_settings_field(second_pane: bool) -> &'static str {
    if second_pane { "compareFilters" } else { "filters" }
}

fn text(value: Option<&Value>) -> Option<&str> {
    value.and_then(Value::as_str)
}

fn number(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::Number(n)) => Some(*n),
        _ => None,
    }
}

fn strings(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        _ => Vec::new(),
    }
}

fn layers(value: &Value) -> Option<Vec<u32>> {
    match value {
        Value::Array(items) => Some(items.iter().filter_map(|v| number(Some(v))).map(|n| n as u32).collect()),
        _ => None,
    }
}

/// A stored device scope (`parseDeviceScope`).
pub fn device_scope_from_value(value: &Value) -> Option<DeviceScope> {
    match value {
        Value::String(_) => match value.as_str()? {
            "own" => Some(DeviceScope::Own),
            "all" => Some(DeviceScope::All),
            _ => None,
        },
        Value::Object(o) => (text(o.get("kind")) == Some("hash"))
            .then(|| text(o.get("machineHash")))
            .flatten()
            .filter(|hash| !hash.is_empty())
            .map(|hash| DeviceScope::Hash(hash.to_owned())),
        _ => None,
    }
}

fn device_scope_value(scope: &DeviceScope) -> Value {
    match scope {
        DeviceScope::Hash(hash) => {
            object([("kind", Value::from("hash")), ("machineHash", Value::from(hash.as_str()))])
        }
        other => Value::from(other.select_value().as_str()),
    }
}

/// The device scopes of a stored array; anything that is not a scope is left
/// out.
pub fn device_scopes_from_value(value: Option<&Value>) -> Vec<DeviceScope> {
    let scopes: Vec<DeviceScope> = match value {
        Some(Value::Array(items)) => items.iter().filter_map(device_scope_from_value).collect(),
        _ => Vec::new(),
    };
    normalize_device_scopes(&scopes)
}

pub(super) fn object<const N: usize>(fields: [(&str, Value); N]) -> Value {
    let mut out = Object::with_capacity(N);
    for (key, value) in fields {
        out.insert(key, value);
    }
    out.into()
}

fn string_list(items: &[String]) -> Value {
    Value::Array(items.iter().map(|s| Value::from(s.as_str())).collect())
}

fn number_list(items: &[u32]) -> Value {
    Value::Array(items.iter().map(|&n| Value::Number(f64::from(n))).collect())
}

/// Reads the properties of a stored filter section that are there, keeping
/// the current value of the others.
struct Section<'a>(Option<&'a Object>);

impl<'a> Section<'a> {
    fn of(parent: Option<&'a Object>, key: &str) -> Self {
        Self(parent.and_then(|o| o.get(key)).and_then(Value::as_object))
    }

    fn get(&self, key: &str) -> Option<&'a Value> {
        self.0.and_then(|o| o.get(key))
    }

    fn choice<T: Copy>(&self, key: &str, from_name: fn(&str) -> Option<T>, into: &mut T) {
        if let Some(value) = text(self.get(key)).and_then(from_name) {
            *into = value;
        }
    }

    fn number(&self, key: &str, into: &mut f64) {
        if let Some(value) = number(self.get(key)) {
            *into = value;
        }
    }

    fn count(&self, key: &str, into: &mut u32) {
        if let Some(value) = number(self.get(key)) {
            *into = value as u32;
        }
    }

    fn text(&self, key: &str, into: &mut String) {
        if let Some(value) = text(self.get(key)) {
            value.clone_into(into);
        }
    }
}

impl AnalyzeFilters {
    /// The defaults; `current_month` (`YYYY-MM`) is where the calendar ends.
    pub fn defaults(current_month: &str) -> Self {
        Self {
            device_scopes: vec![DeviceScope::Own],
            app_scopes: Vec::new(),
            typing_test_scopes: Vec::new(),
            run_id_scopes: Vec::new(),
            filter_dimension: FilterDimension::App,
            heatmap: HeatmapFilters {
                selected_layers: vec![0],
                groups: vec![vec![0]],
                frequent_used_n: 10.0,
                aggregate_mode: AggregateMode::Cell,
                normalization: HeatmapNormalization::Absolute,
                key_group_filter: KeyGroupFilter::All,
                mode: HeatmapMode::Count,
            },
            wpm: WpmFilters {
                view_mode: WpmViewMode::TimeSeries,
                min_active_ms: 60_000.0,
                granularity: Granularity::Auto,
            },
            interval: IntervalFilters {
                unit: IntervalUnit::Sec,
                view_mode: IntervalViewMode::TimeSeries,
                distribution_section: DistributionSection::Interval,
            },
            activity: ActivityFilters {
                metric: ActivityMetric::Keystrokes,
                view: ActivityView::Grid,
                calendar: CalendarFilters {
                    normalization: CalendarNormalization::Absolute,
                    months_to_show: 6,
                    end_month_iso: current_month.to_owned(),
                },
            },
            layer: LayerFilters { view_mode: LayerViewMode::Keystrokes, base_layer: 0 },
            ergonomics: ErgonomicsFilters {
                view_mode: ErgonomicsViewMode::Snapshot,
                period: LearningPeriod::Week,
                min_sample_keystrokes: DEFAULT_LEARNING_MIN_SAMPLE,
            },
            bigrams: BigramFilters {
                top_limit: 10.0,
                slow_limit: 10.0,
                finger_limit: 20.0,
                pair_interval_threshold_ms: 0.0,
                gram: 2,
            },
            layout_comparison: LayoutComparisonFilters {
                source_layout_id: "qwerty".to_owned(),
                target_layout_id: None,
            },
        }
    }

    /// The filters of `analyze.filters` in a settings file, the defaults for
    /// what it does not hold.
    pub fn restore(saved: Option<&Value>, current_month: &str) -> Self {
        let mut out = Self::defaults(current_month);
        let Some(saved) = saved.and_then(Value::as_object) else { return out };
        out.device_scopes = device_scopes_from_value(saved.get("deviceScopes"));
        out.app_scopes = normalize_app_scopes(&strings(saved.get("appScopes")));
        out.typing_test_scopes = normalize_app_scopes(&strings(saved.get("typingTestScopes")));
        out.run_id_scopes = normalize_app_scopes(&strings(saved.get("runIdScopes")));
        out.filter_dimension = parse_filter_dimension(saved.get("filterDimension"));
        out.apply_tab_settings(saved);
        out
    }

    /// Lays the per-tab sections of `saved` over the current ones, property
    /// by property.
    pub(super) fn apply_tab_settings(&mut self, saved: &Object) {
        let s = Section::of(Some(saved), "heatmap");
        if let Some(value) = s.get("selectedLayers").and_then(layers) {
            self.heatmap.selected_layers = value;
        }
        if let Some(Value::Array(groups)) = s.get("groups") {
            self.heatmap.groups = groups.iter().filter_map(layers).collect();
        }
        s.number("frequentUsedN", &mut self.heatmap.frequent_used_n);
        s.choice("aggregateMode", AggregateMode::from_name, &mut self.heatmap.aggregate_mode);
        s.choice("normalization", HeatmapNormalization::from_name, &mut self.heatmap.normalization);
        s.choice("keyGroupFilter", KeyGroupFilter::from_name, &mut self.heatmap.key_group_filter);
        s.choice("mode", HeatmapMode::from_name, &mut self.heatmap.mode);

        let s = Section::of(Some(saved), "wpm");
        s.choice("viewMode", WpmViewMode::from_name, &mut self.wpm.view_mode);
        s.number("minActiveMs", &mut self.wpm.min_active_ms);
        match s.get("granularity") {
            Some(Value::Number(ms)) => self.wpm.granularity = Granularity::Ms(*ms),
            value if text(value) == Some("auto") => self.wpm.granularity = Granularity::Auto,
            _ => {}
        }

        let s = Section::of(Some(saved), "interval");
        s.choice("unit", IntervalUnit::from_name, &mut self.interval.unit);
        s.choice("viewMode", IntervalViewMode::from_name, &mut self.interval.view_mode);
        s.choice(
            "distributionSection",
            DistributionSection::from_name,
            &mut self.interval.distribution_section,
        );

        let activity = Section::of(Some(saved), "activity");
        activity.choice("metric", ActivityMetric::from_name, &mut self.activity.metric);
        activity.choice("view", ActivityView::from_name, &mut self.activity.view);
        let s = Section::of(activity.0, "calendar");
        let calendar = &mut self.activity.calendar;
        s.choice("normalization", CalendarNormalization::from_name, &mut calendar.normalization);
        s.count("monthsToShow", &mut calendar.months_to_show);
        s.text("endMonthIso", &mut calendar.end_month_iso);

        let s = Section::of(Some(saved), "layer");
        s.choice("viewMode", LayerViewMode::from_name, &mut self.layer.view_mode);
        s.count("baseLayer", &mut self.layer.base_layer);

        let s = Section::of(Some(saved), "ergonomics");
        s.choice("viewMode", ErgonomicsViewMode::from_name, &mut self.ergonomics.view_mode);
        s.choice("period", LearningPeriod::from_name, &mut self.ergonomics.period);
        s.number("minSampleKeystrokes", &mut self.ergonomics.min_sample_keystrokes);

        let s = Section::of(Some(saved), "bigrams");
        s.number("topLimit", &mut self.bigrams.top_limit);
        s.number("slowLimit", &mut self.bigrams.slow_limit);
        s.number("fingerLimit", &mut self.bigrams.finger_limit);
        s.number("pairIntervalThresholdMs", &mut self.bigrams.pair_interval_threshold_ms);
        match number(s.get("gram")) {
            Some(2.0) => self.bigrams.gram = 2,
            Some(3.0) => self.bigrams.gram = 3,
            _ => {}
        }

        let s = Section::of(Some(saved), "layoutComparison");
        s.text("sourceLayoutId", &mut self.layout_comparison.source_layout_id);
        match s.get("targetLayoutId") {
            Some(Value::Null) => self.layout_comparison.target_layout_id = None,
            Some(value) => {
                if let Some(id) = value.as_str() {
                    self.layout_comparison.target_layout_id = Some(id.to_owned());
                }
            }
            None => {}
        }
    }

    /// The filters as a settings file and a saved condition hold them.
    pub fn to_value(&self) -> Value {
        let n = Value::Number;
        let s = |text: &str| Value::from(text);
        let u = |count: u32| Value::Number(f64::from(count));
        let h = &self.heatmap;
        let heatmap = object([
            ("selectedLayers", number_list(&h.selected_layers)),
            ("groups", Value::Array(h.groups.iter().map(|g| number_list(g)).collect())),
            ("frequentUsedN", n(h.frequent_used_n)),
            ("aggregateMode", s(h.aggregate_mode.as_str())),
            ("normalization", s(h.normalization.as_str())),
            ("keyGroupFilter", s(h.key_group_filter.as_str())),
            ("mode", s(h.mode.as_str())),
        ]);
        let wpm = object([
            ("viewMode", s(self.wpm.view_mode.as_str())),
            ("minActiveMs", n(self.wpm.min_active_ms)),
            (
                "granularity",
                match self.wpm.granularity {
                    Granularity::Auto => s("auto"),
                    Granularity::Ms(ms) => n(ms),
                },
            ),
        ]);
        let interval = object([
            ("unit", s(self.interval.unit.as_str())),
            ("viewMode", s(self.interval.view_mode.as_str())),
            ("distributionSection", s(self.interval.distribution_section.as_str())),
        ]);
        let calendar = &self.activity.calendar;
        let activity = object([
            ("metric", s(self.activity.metric.as_str())),
            ("view", s(self.activity.view.as_str())),
            (
                "calendar",
                object([
                    ("normalization", s(calendar.normalization.as_str())),
                    ("monthsToShow", u(calendar.months_to_show)),
                    ("endMonthIso", s(&calendar.end_month_iso)),
                ]),
            ),
        ]);
        let layer =
            object([("viewMode", s(self.layer.view_mode.as_str())), ("baseLayer", u(self.layer.base_layer))]);
        let ergonomics = object([
            ("viewMode", s(self.ergonomics.view_mode.as_str())),
            ("period", s(self.ergonomics.period.as_str())),
            ("minSampleKeystrokes", n(self.ergonomics.min_sample_keystrokes)),
        ]);
        let b = &self.bigrams;
        let bigrams = object([
            ("topLimit", n(b.top_limit)),
            ("slowLimit", n(b.slow_limit)),
            ("fingerLimit", n(b.finger_limit)),
            ("pairIntervalThresholdMs", n(b.pair_interval_threshold_ms)),
            ("gram", u(u32::from(b.gram))),
        ]);
        let layout = &self.layout_comparison;
        let layout_comparison = object([
            ("sourceLayoutId", s(&layout.source_layout_id)),
            ("targetLayoutId", layout.target_layout_id.as_deref().map_or(Value::Null, s)),
        ]);
        object([
            ("deviceScopes", Value::Array(self.device_scopes.iter().map(device_scope_value).collect())),
            ("appScopes", string_list(&self.app_scopes)),
            ("typingTestScopes", string_list(&self.typing_test_scopes)),
            ("runIdScopes", string_list(&self.run_id_scopes)),
            ("filterDimension", s(self.filter_dimension.as_str())),
            ("heatmap", heatmap),
            ("wpm", wpm),
            ("interval", interval),
            ("activity", activity),
            ("layer", layer),
            ("ergonomics", ergonomics),
            ("bigrams", bigrams),
            ("layoutComparison", layout_comparison),
        ])
    }

    /// The filters charts query on `tab`: the dimension that is not driven
    /// has no scopes, the By App tab has no app filter, and runs only narrow
    /// a chosen typing test.
    pub fn effective(&self, tab: Option<AnalysisTab>) -> Self {
        let mut out = self.clone();
        let typing_test = self.filter_dimension == FilterDimension::TypingTest;
        if typing_test || tab == Some(AnalysisTab::ByApp) {
            out.app_scopes.clear();
        }
        if !typing_test {
            out.typing_test_scopes.clear();
        }
        if !typing_test || self.typing_test_scopes.is_empty() {
            out.run_id_scopes.clear();
        }
        out
    }
}

/// `app` for anything but `typingTest`.
pub fn parse_filter_dimension(value: Option<&Value>) -> FilterDimension {
    if text(value) == Some("typingTest") { FilterDimension::TypingTest } else { FilterDimension::App }
}
