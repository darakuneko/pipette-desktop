// SPDX-License-Identifier: GPL-2.0-or-later
//! The rules of `analyze.filters` (`src/shared/types/analyze-filters.ts`).

use pipette_js_json::{Value, parse};

use super::rule::Rule;
use crate::js;

pub(super) fn is_positive_int(value: &Value) -> bool {
    js::number(Some(value)).is_some_and(|n| js::is_integer(n) && n >= 1.0)
}

fn is_non_negative_int(value: &Value) -> bool {
    js::number(Some(value)).is_some_and(|n| js::is_integer(n) && n >= 0.0)
}

fn is_one_of(value: &Value, options: &[&str]) -> bool {
    js::string(Some(value)).and_then(|s| s.as_str()).is_some_and(|s| options.contains(&s))
}

fn is_text(value: &Value) -> bool {
    matches!(value, Value::String(_))
}

fn is_text_array(value: &Value) -> bool {
    matches!(value, Value::Array(items) if items.iter().all(is_text))
}

fn is_layer_array(value: &Value) -> bool {
    matches!(value, Value::Array(items) if items.iter().all(is_non_negative_int))
}

/// At most one scope.
fn is_device_scopes(value: &Value) -> bool {
    let Some([scope]) = js::array(Some(value)).map(Vec::as_slice) else { return false };
    is_one_of(scope, &["own", "all"])
        || scope.as_object().is_some_and(|o| {
            o.get("kind").is_some_and(|k| is_one_of(k, &["hash"]))
                && js::string(o.get("machineHash")).is_some_and(|h| !h.is_empty())
        })
}

fn is_end_month(value: &Value) -> bool {
    let Some(text) = js::string(Some(value)).and_then(|s| s.as_str()) else { return false };
    let Some((year, month)) = text.split_once('-') else { return false };
    year.len() == 4
        && year.bytes().all(|b| b.is_ascii_digit())
        && matches!(month, "01" | "02" | "03" | "04" | "05" | "06" | "07" | "08" | "09" | "10" | "11" | "12")
}

use Rule::{Field, Section};

const HEATMAP: &[(&str, Rule)] = &[
    ("selectedLayers", Field(is_layer_array)),
    ("groups", Field(|v| matches!(v, Value::Array(groups) if groups.iter().all(is_layer_array)))),
    ("frequentUsedN", Field(is_positive_int)),
    ("aggregateMode", Field(|v| is_one_of(v, &["cell", "char"]))),
    ("normalization", Field(|v| is_one_of(v, &["absolute", "perHour", "shareOfTotal"]))),
    ("keyGroupFilter", Field(|v| is_one_of(v, &["all", "char", "modifier", "layerOp"]))),
    ("mode", Field(|v| is_one_of(v, &["count", "speed", "duration"]))),
];

const WPM: &[(&str, Rule)] = &[
    ("viewMode", Field(|v| is_one_of(v, &["timeSeries", "timeOfDay"]))),
    ("minActiveMs", Field(is_positive_int)),
    ("granularity", Field(|v| is_one_of(v, &["auto"]) || is_positive_int(v))),
];

const INTERVAL: &[(&str, Rule)] = &[
    ("unit", Field(|v| is_one_of(v, &["sec", "ms"]))),
    ("viewMode", Field(|v| is_one_of(v, &["timeSeries", "distribution"]))),
    ("distributionSection", Field(|v| is_one_of(v, &["interval", "duration", "tappingTerm"]))),
];

const CALENDAR: &[(&str, Rule)] = &[
    ("normalization", Field(|v| is_one_of(v, &["absolute", "shareOfWeekly", "shareOfTotal"]))),
    ("monthsToShow", Field(|v| matches!(js::number(Some(v)), Some(1.0 | 3.0 | 6.0 | 12.0)))),
    ("endMonthIso", Field(is_end_month)),
];

const ACTIVITY: &[(&str, Rule)] = &[
    ("metric", Field(|v| is_one_of(v, &["keystrokes", "wpm", "sessions"]))),
    ("view", Field(|v| is_one_of(v, &["grid", "calendar"]))),
    ("calendar", Section(CALENDAR)),
];

const LAYER: &[(&str, Rule)] = &[
    ("viewMode", Field(|v| is_one_of(v, &["keystrokes", "activations"]))),
    ("baseLayer", Field(is_non_negative_int)),
];

const ERGONOMICS: &[(&str, Rule)] = &[
    ("viewMode", Field(|v| is_one_of(v, &["snapshot", "learning"]))),
    ("period", Field(|v| is_one_of(v, &["week", "month"]))),
    ("minSampleKeystrokes", Field(is_non_negative_int)),
];

const BIGRAMS: &[(&str, Rule)] = &[
    ("topLimit", Field(is_positive_int)),
    ("slowLimit", Field(is_positive_int)),
    ("fingerLimit", Field(is_positive_int)),
    ("pairIntervalThresholdMs", Field(is_non_negative_int)),
    ("gram", Field(|v| matches!(js::number(Some(v)), Some(2.0 | 3.0)))),
];

const LAYOUT_COMPARISON: &[(&str, Rule)] =
    &[("sourceLayoutId", Field(is_text)), ("targetLayoutId", Field(|v| *v == Value::Null || is_text(v)))];

/// The properties of a pane's filters.
pub(super) const FILTERS: &[(&str, Rule)] = &[
    ("deviceScopes", Field(is_device_scopes)),
    ("appScopes", Field(is_text_array)),
    ("typingTestScopes", Field(is_text_array)),
    ("runIdScopes", Field(is_text_array)),
    ("filterDimension", Field(|v| is_one_of(v, &["app", "typingTest"]))),
    ("heatmap", Section(HEATMAP)),
    ("wpm", Section(WPM)),
    ("interval", Section(INTERVAL)),
    ("activity", Section(ACTIVITY)),
    ("layer", Section(LAYER)),
    ("ergonomics", Section(ERGONOMICS)),
    ("bigrams", Section(BIGRAMS)),
    ("layoutComparison", Section(LAYOUT_COMPARISON)),
];

/// The filters a pane fills in (`src/shared/analyze-filter-defaults.ts`), with
/// `month` (`YYYY-MM`) as the calendar's last one.
pub(super) fn default_filters(month: &str) -> Option<Value> {
    let text = r#"{"deviceScopes":["own"],"appScopes":[],"typingTestScopes":[],"runIdScopes":[],
        "filterDimension":"app",
        "heatmap":{"selectedLayers":[0],"groups":[[0]],"frequentUsedN":10,"aggregateMode":"cell",
            "normalization":"absolute","keyGroupFilter":"all","mode":"count"},
        "wpm":{"viewMode":"timeSeries","minActiveMs":60000,"granularity":"auto"},
        "interval":{"unit":"sec","viewMode":"timeSeries","distributionSection":"interval"},
        "activity":{"metric":"keystrokes","view":"grid",
            "calendar":{"normalization":"absolute","monthsToShow":6,"endMonthIso":"MONTH"}},
        "layer":{"viewMode":"keystrokes","baseLayer":0},
        "ergonomics":{"viewMode":"snapshot","period":"week","minSampleKeystrokes":1000},
        "bigrams":{"topLimit":10,"slowLimit":10,"fingerLimit":20,"pairIntervalThresholdMs":0,"gram":2},
        "layoutComparison":{"sourceLayoutId":"qwerty","targetLayoutId":null}}"#;
    parse(&text.replace("MONTH", month)).ok()
}
