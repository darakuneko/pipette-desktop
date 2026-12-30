// SPDX-License-Identifier: GPL-2.0-or-later
//! Which `analyze.filters` of a settings file are valid
//! (`src/shared/types/analyze-filters.ts`).

use pipette_js_json::{Object, Value};

use crate::js;

pub(crate) fn is_positive_int(value: Option<&Value>) -> bool {
    js::number(value).is_some_and(|n| js::is_integer(n) && n >= 1.0)
}

fn is_non_negative_int(value: Option<&Value>) -> bool {
    js::number(value).is_some_and(|n| js::is_integer(n) && n >= 0.0)
}

fn is_one_of(value: Option<&Value>, options: &[&str]) -> bool {
    js::string(value).and_then(|s| s.as_str()).is_some_and(|s| options.contains(&s))
}

fn is_string_array(value: Option<&Value>) -> bool {
    js::array(value).is_some_and(|items| items.iter().all(|v| js::string(Some(v)).is_some()))
}

/// Whether `check` passes a property that is there.
fn optional(object: &Object, key: &str, check: impl Fn(Option<&Value>) -> bool) -> bool {
    let value = object.get(key);
    value.is_none() || check(value)
}

/// Whether `value` is absent or a plain object `check` passes.
fn section(value: Option<&Value>, check: impl Fn(&Object) -> bool) -> bool {
    match value {
        None | Some(Value::Null) => true,
        Some(Value::Object(object)) => check(object),
        Some(_) => false,
    }
}

fn is_layer_array(value: Option<&Value>) -> bool {
    js::array(value).is_some_and(|items| items.iter().all(|v| is_non_negative_int(Some(v))))
}

fn is_valid_device_scopes(value: Option<&Value>) -> bool {
    // At most one scope.
    let Some([scope]) = js::array(value).map(Vec::as_slice) else { return false };
    is_one_of(Some(scope), &["own", "all"])
        || scope.as_object().is_some_and(|o| {
            is_one_of(o.get("kind"), &["hash"])
                && js::string(o.get("machineHash")).is_some_and(|h| !h.is_empty())
        })
}

fn is_end_month(value: Option<&Value>) -> bool {
    let Some(text) = js::string(value).and_then(|s| s.as_str()) else { return false };
    let Some((year, month)) = text.split_once('-') else { return false };
    year.len() == 4
        && year.bytes().all(|b| b.is_ascii_digit())
        && matches!(month, "01" | "02" | "03" | "04" | "05" | "06" | "07" | "08" | "09" | "10" | "11" | "12")
}

fn is_valid_heatmap(o: &Object) -> bool {
    optional(o, "selectedLayers", is_layer_array)
        && optional(o, "groups", |v| {
            js::array(v).is_some_and(|groups| groups.iter().all(|g| is_layer_array(Some(g))))
        })
        && optional(o, "frequentUsedN", is_positive_int)
        && optional(o, "aggregateMode", |v| is_one_of(v, &["cell", "char"]))
        && optional(o, "normalization", |v| is_one_of(v, &["absolute", "perHour", "shareOfTotal"]))
        && optional(o, "keyGroupFilter", |v| is_one_of(v, &["all", "char", "modifier", "layerOp"]))
        && optional(o, "mode", |v| is_one_of(v, &["count", "speed", "duration"]))
}

fn is_valid_wpm(o: &Object) -> bool {
    optional(o, "viewMode", |v| is_one_of(v, &["timeSeries", "timeOfDay"]))
        && optional(o, "minActiveMs", is_positive_int)
        && optional(o, "granularity", |v| is_one_of(v, &["auto"]) || is_positive_int(v))
}

fn is_valid_interval(o: &Object) -> bool {
    optional(o, "unit", |v| is_one_of(v, &["sec", "ms"]))
        && optional(o, "viewMode", |v| is_one_of(v, &["timeSeries", "distribution"]))
        && optional(o, "distributionSection", |v| is_one_of(v, &["interval", "duration", "tappingTerm"]))
}

fn is_valid_activity_calendar(o: &Object) -> bool {
    optional(o, "normalization", |v| is_one_of(v, &["absolute", "shareOfWeekly", "shareOfTotal"]))
        && optional(o, "monthsToShow", |v| matches!(js::number(v), Some(1.0 | 3.0 | 6.0 | 12.0)))
        && optional(o, "endMonthIso", is_end_month)
}

fn is_valid_activity(o: &Object) -> bool {
    optional(o, "metric", |v| is_one_of(v, &["keystrokes", "wpm", "sessions"]))
        && optional(o, "view", |v| is_one_of(v, &["grid", "calendar"]))
        && section(o.get("calendar"), is_valid_activity_calendar)
}

fn is_valid_layer(o: &Object) -> bool {
    optional(o, "viewMode", |v| is_one_of(v, &["keystrokes", "activations"]))
        && optional(o, "baseLayer", is_non_negative_int)
}

fn is_valid_ergonomics(o: &Object) -> bool {
    optional(o, "viewMode", |v| is_one_of(v, &["snapshot", "learning"]))
        && optional(o, "period", |v| is_one_of(v, &["week", "month"]))
        && optional(o, "minSampleKeystrokes", is_non_negative_int)
}

fn is_valid_bigrams(o: &Object) -> bool {
    optional(o, "topLimit", is_positive_int)
        && optional(o, "slowLimit", is_positive_int)
        && optional(o, "fingerLimit", is_positive_int)
        && optional(o, "pairIntervalThresholdMs", is_non_negative_int)
        && optional(o, "gram", |v| matches!(js::number(v), Some(2.0 | 3.0)))
}

fn is_valid_layout_comparison(o: &Object) -> bool {
    let is_string = |v: Option<&Value>| js::string(v).is_some();
    optional(o, "sourceLayoutId", is_string)
        && optional(o, "targetLayoutId", |v| matches!(v, Some(Value::Null)) || is_string(v))
}

pub fn is_valid_analyze_filter_settings(value: Option<&Value>) -> bool {
    section(value, |o| {
        optional(o, "deviceScopes", is_valid_device_scopes)
            && optional(o, "appScopes", is_string_array)
            && optional(o, "typingTestScopes", is_string_array)
            && optional(o, "runIdScopes", is_string_array)
            && optional(o, "filterDimension", |v| is_one_of(v, &["app", "typingTest"]))
            && section(o.get("heatmap"), is_valid_heatmap)
            && section(o.get("wpm"), is_valid_wpm)
            && section(o.get("interval"), is_valid_interval)
            && section(o.get("activity"), is_valid_activity)
            && section(o.get("layer"), is_valid_layer)
            && section(o.get("ergonomics"), is_valid_ergonomics)
            && section(o.get("bigrams"), is_valid_bigrams)
            && section(o.get("layoutComparison"), is_valid_layout_comparison)
    })
}
