// SPDX-License-Identifier: GPL-2.0-or-later
//! The content rules of a keyboard's settings file,
//! `sync/keyboards/{uid}/pipette_settings.json`
//! (`src/shared/pipette-settings-normalize.ts`). The store reads and writes
//! the file as text.
//!
//! Any JSON object is a settings file, also one a newer app wrote. A value
//! that does not follow its rule reads as absent by itself and stays in the
//! file until the user changes it; so do unknown properties.

mod analyze_filters;
mod config_rules;
mod rule;

use indexmap::IndexMap;
use pipette_js_json::{JsString, Object, Value};
use pipette_layout::ergonomics::{FingerType, is_pos_key};
use pipette_time::{date_string_ms, iso_8601_millis, local_date_ms, now_ms};

use crate::js;
use analyze_filters::{FILTERS, default_filters, is_positive_int};
use config_rules::CONFIG;
pub(crate) use config_rules::{ROMAJI_CASE_STYLES, ROMAJI_STYLES, WEAK_SPOT_FIELDS, weak_spot_offers};
use rule::{Rule, entry, readable_object, rule_of};

/// The fields of a settings file, in the order a write stores them.
const FIELDS: [&str; 39] = [
    "_rev",
    "keyboardLayout",
    "autoAdvance",
    "layerPanelOpen",
    "basicViewType",
    "splitKeyMode",
    "quickSelect",
    "keymapScale",
    "keyEditorZoom",
    "layerNames",
    "typingTestResults",
    "typingTestConfig",
    "typingTestMonkeytypeConfig",
    "typingTestLanguage",
    "typingTestViewOnly",
    "typingTestViewOnlyWindowSize",
    "typingTestViewOnlyAlwaysOnTop",
    "typingTestViewOnlyOpacity",
    "typingTestMemory",
    "typingTestDisplayLines",
    "typingTestFontSize",
    "typingTestHideKeymap",
    "typingTestHideStatsRow",
    "typingTestHideControls",
    "typingTestSaveUnnamed",
    "typingTestComparisonBaselines",
    "typingTestSettingsPanelOpen",
    "typingRecordEnabled",
    "typingSyncSpanDays",
    "viewMode",
    "analyze",
    "viewMatrix",
    "viewMatrixWires",
    "layerHoverPreview",
    "layerHoverPreviewDelayMs",
    "layerHoverAutoSwitch",
    "layerHoverAutoSwitchMs",
    "entryHoverPreview",
    "keycodeTabOrder",
];

pub(crate) const VIEW_MODES: [&str; 3] = ["editor", "typingView", "typingTest"];

fn is_string_in(value: &Value, options: &[&str]) -> bool {
    js::string(Some(value)).and_then(|s| s.as_str()).is_some_and(|s| options.contains(&s))
}

fn is_text(value: &Value) -> bool {
    matches!(value, Value::String(_))
}

/// Whether `value` is `null` or follows `check`.
fn or_null(value: &Value, check: impl Fn(&Value) -> bool) -> bool {
    *value == Value::Null || check(value)
}

fn boolean(value: &Value) -> bool {
    or_null(value, |v| matches!(v, Value::Bool(_)))
}

fn number(value: &Value) -> bool {
    or_null(value, |v| matches!(v, Value::Number(_)))
}

fn text(value: &Value) -> bool {
    or_null(value, is_text)
}

fn object(value: &Value) -> bool {
    or_null(value, |v| v.as_object().is_some())
}

fn in_range(value: &Value, min: f64, max: f64) -> bool {
    or_null(value, |v| js::number(Some(v)).is_some_and(|n| (min..=max).contains(&n)))
}

fn is_finger_type(value: &Value) -> bool {
    js::string(Some(value)).and_then(|s| s.as_str()).and_then(FingerType::from_name).is_some()
}

fn is_finger_assignment(position: &JsString, finger: &Value) -> bool {
    is_pos_key(&position.to_string_lossy()) && is_finger_type(finger)
}

fn is_iso_timestamp(value: Option<&Value>) -> bool {
    js::string(value).is_some_and(|s| !s.is_empty() && date_string_ms(s).is_some())
}

fn is_goal_history_entry(value: &Value) -> bool {
    value.as_object().is_some_and(|o| {
        o.get("days").is_some_and(is_positive_int)
            && o.get("keystrokes").is_some_and(is_positive_int)
            && is_iso_timestamp(o.get("effectiveFrom"))
    })
}

fn is_view_matrix_cell(position: &JsString, cell: &Value) -> bool {
    let index = |v: Option<&Value>| js::number(v).is_some_and(|n| js::is_integer(n) && n >= 0.0);
    is_pos_key(&position.to_string_lossy())
        && cell.as_object().is_some_and(|c| index(c.get("row")) && index(c.get("col")))
}

fn is_comparison_baseline(value: &Value) -> bool {
    value.as_object().is_some_and(|b| {
        b.get("kind").is_some_and(|k| is_string_in(k, &["previous", "best", "average", "pinned", "off"]))
            && b.get("pinnedDate").is_none_or(text)
    })
}

/// Whether `item` is a saved typing test result: what identifies it and what
/// every list shows.
fn is_typing_test_result(item: &Value) -> bool {
    item.as_object().is_some_and(|r| {
        r.get("date").is_some_and(is_text)
            && js::number(r.get("wpm")).is_some()
            && js::number(r.get("accuracy")).is_some()
    })
}

/// Whether `value` is one comparison baseline per condition key.
pub(crate) fn is_comparison_baselines(value: &Value) -> bool {
    value.as_object().is_some_and(|o| o.iter().all(|(_, baseline)| is_comparison_baseline(baseline)))
}

use Rule::{Field, Items, List, Map, Records, Section};

const ANALYZE: &[(&str, Rule)] = &[
    ("fingerAssignments", Map(is_finger_assignment)),
    ("goalDays", Field(|v| or_null(v, is_positive_int))),
    ("goalKeystrokes", Field(|v| or_null(v, is_positive_int))),
    ("goalHistory", List(is_goal_history_entry)),
    ("filters", Section(FILTERS)),
    ("compareFilters", Section(FILTERS)),
    ("showBenchmark", Field(boolean)),
];

/// The rule of each field. A `null` is accepted where the TypeScript accepts
/// one.
const RULES: &[(&str, Rule)] = &[
    ("_rev", Field(|v| js::number(Some(v)) == Some(1.0))),
    ("keyboardLayout", Field(is_text)),
    ("autoAdvance", Field(|v| matches!(v, Value::Bool(_)))),
    ("layerNames", Items(is_text)),
    ("typingTestResults", Records(is_typing_test_result)),
    ("typingTestConfig", Section(CONFIG)),
    ("typingTestMonkeytypeConfig", Section(CONFIG)),
    ("typingTestLanguage", Field(text)),
    ("layerPanelOpen", Field(boolean)),
    (
        "basicViewType",
        Field(|v| or_null(v, |v| is_string_in(v, &["ansi", "iso", "jis", "list", "keyboard"]))),
    ),
    ("splitKeyMode", Field(|v| or_null(v, |v| is_string_in(v, &["split", "flat"])))),
    ("quickSelect", Field(boolean)),
    ("keymapScale", Field(|v| in_range(v, 0.3, 2.0))),
    ("keyEditorZoom", Field(|v| in_range(v, 50.0, 200.0))),
    ("typingTestViewOnly", Field(boolean)),
    (
        "typingTestViewOnlyWindowSize",
        Field(|v| {
            or_null(v, |v| {
                v.as_object().is_some_and(|size| {
                    js::number(size.get("width")).is_some() && js::number(size.get("height")).is_some()
                })
            })
        }),
    ),
    ("typingTestViewOnlyAlwaysOnTop", Field(boolean)),
    ("typingTestViewOnlyOpacity", Field(number)),
    ("typingTestMemory", Field(object)),
    ("typingTestDisplayLines", Field(number)),
    ("typingTestFontSize", Field(number)),
    ("typingTestHideKeymap", Field(boolean)),
    ("typingTestHideStatsRow", Field(boolean)),
    ("typingTestHideControls", Field(boolean)),
    ("typingTestSaveUnnamed", Field(boolean)),
    ("typingTestComparisonBaselines", Map(|_, baseline| is_comparison_baseline(baseline))),
    ("typingTestSettingsPanelOpen", Field(boolean)),
    ("typingRecordEnabled", Field(boolean)),
    (
        "typingSyncSpanDays",
        Field(|v| or_null(v, |v| matches!(js::number(Some(v)), Some(1.0 | 7.0 | 30.0 | 90.0)))),
    ),
    ("viewMode", Field(|v| or_null(v, |v| is_string_in(v, &VIEW_MODES)))),
    ("analyze", Section(ANALYZE)),
    ("viewMatrix", Map(is_view_matrix_cell)),
    ("viewMatrixWires", Field(boolean)),
    ("layerHoverPreview", Field(boolean)),
    // Type only: the app clamps a value out of range.
    ("layerHoverPreviewDelayMs", Field(number)),
    ("layerHoverAutoSwitch", Field(boolean)),
    ("layerHoverAutoSwitchMs", Field(number)),
    ("entryHoverPreview", Field(boolean)),
    ("keycodeTabOrder", List(is_text)),
];

/// The fields of the object `stored` that can be read; the others are left out
/// and take their default.
pub fn readable_settings(stored: &Value) -> Option<Value> {
    stored.as_object().map(|o| Value::Object(readable_object(o, RULES)))
}

/// The settings of a keyboard, as its file holds them: every property, in its
/// order. A field without a value keeps a place, so that setting it later
/// writes it there and not at the end.
#[derive(Clone, Debug, PartialEq)]
pub struct PipetteSettings(IndexMap<JsString, Option<Value>>);

impl PipetteSettings {
    /// The stored value of a property, whether it can be read or not.
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0.get(key).and_then(Option::as_ref)
    }

    /// Sets a field, or leaves it without a value.
    pub fn set(&mut self, key: &str, value: Option<Value>) {
        self.0.insert(key.into(), value);
    }

    /// The object the file holds, as `JSON.stringify` writes it.
    pub fn to_value(&self) -> Value {
        let fields = self.0.iter().filter_map(|(k, v)| v.clone().map(|v| (k.clone(), v)));
        Value::Object(fields.collect())
    }

    /// The fields that can be read ([`readable_settings`]).
    pub fn readable(&self) -> Value {
        readable_settings(&self.to_value()).unwrap_or_else(|| Value::Object(Object::new()))
    }

    /// The text of the settings file.
    pub fn to_json(&self) -> String {
        pipette_js_json::stringify(&self.to_value())
    }
}

/// The settings in a parsed file, or `None` when it is no object. They are laid
/// out as a write stores them: the known fields first, in their order, then
/// the other properties in the file's order.
pub fn settings_of_value(parsed: &Value) -> Option<PipetteSettings> {
    let o = parsed.as_object()?;
    let mut fields: IndexMap<JsString, Option<Value>> =
        FIELDS.iter().map(|&field| (field.into(), None)).collect();
    fields.extend(o.iter().map(|(k, v)| (k.clone(), Some(v.clone()))));
    Some(PipetteSettings(fields))
}

/// The settings in a file's text, or `None` when it is not JSON or no object.
pub fn parse_pipette_settings(raw: &str) -> Option<PipetteSettings> {
    settings_of_value(&pipette_js_json::parse(raw).ok()?)
}

/// The `YYYY-MM` of `ms` in the system time zone.
fn local_month(ms: i64) -> String {
    let utc = iso_8601_millis(ms);
    let number = |from: usize, to: usize| utc.get(from..to).and_then(|t| t.parse::<i64>().ok());
    let (Some(year), Some(month)) = (number(0, 4), number(5, 7)) else { return String::new() };
    // The local month is the UTC one or a neighbour of it.
    let starts = |offset: i64| local_date_ms(year, month - 1 + offset, 1);
    let offset = if starts(0).is_some_and(|start| ms < start) {
        -1
    } else {
        i64::from(starts(1).is_some_and(|start| ms >= start))
    };
    let months = year * 12 + month - 1 + offset;
    format!("{:04}-{:02}", months / 12, months % 12 + 1)
}

/// What the writers of `analyze` fill in for a value they did not get. A patch
/// of a top-level field holds only what the user changed.
fn analyze_default(name: &JsString, month: &str) -> Option<Value> {
    match name.as_str()? {
        "goalDays" => Some(js::num(10.0)),
        "goalKeystrokes" => Some(js::num(1000.0)),
        "filters" | "compareFilters" => default_filters(month),
        _ => None,
    }
}

/// `stored` with the fields of `patch`, so that the writers of the fields of
/// `analyze` do not replace each other's.
fn merge_analyze(stored: Option<&Value>, patch: &Object, month: &str) -> Object {
    let mut merged = js::record(stored).cloned().unwrap_or_default();
    for (name, value) in patch.iter() {
        let value = match rule_of(ANALYZE, name) {
            Some(rule) => {
                let default = analyze_default(name, month);
                rule.keep_unread(entry(&merged, name), value.clone(), default.as_ref())
            }
            None => value.clone(),
        };
        merged.insert(name.clone(), value);
    }
    merged
}

/// [`merge_defined`] with `month` as the current one.
fn merge_in(base: &PipetteSettings, patch: &Object, month: &str) -> PipetteSettings {
    let mut merged = base.clone();
    // `_rev` stays the file's: the app sends 1 along with every patch.
    for (key, value) in patch.iter().filter(|(key, _)| **key != *"_rev") {
        let rule = rule_of(RULES, key);
        let before = merged.0.get(key).and_then(Option::as_ref);
        let next = match value {
            Value::Null => rule.and_then(|rule| rule.cleared(before)),
            Value::Object(analyze) if *key == *"analyze" => {
                Some(Value::Object(merge_analyze(before, analyze, month)))
            }
            value => Some(match rule {
                Some(rule) => rule.keep_unread(before, value.clone(), None),
                None => value.clone(),
            }),
        };
        match merged.0.get_mut(key) {
            Some(slot) => *slot = next,
            None => {
                if next.is_some() {
                    merged.0.insert(key.clone(), next);
                }
            }
        }
    }
    merged
}

/// `base` with the fields of `patch`: a field the patch lacks stays, `null`
/// removes one, and `analyze` merges one level deeper. What `base` holds that
/// cannot be read stays where the patch could not have meant to remove it.
pub fn merge_defined(base: &PipetteSettings, patch: &Object) -> PipetteSettings {
    merge_in(base, patch, &local_month(now_ms()))
}

/// Whether the change from `before` to `after` can be written: what it brings
/// in follows the rules, while what was already stored may stay as it is.
pub fn is_acceptable_change(before: &PipetteSettings, after: &PipetteSettings) -> bool {
    REQUIRED.iter().all(|key| after.get(key).is_some() || before.get(key).is_none())
        && RULES
            .iter()
            .all(|(key, rule)| after.get(key).is_none_or(|value| rule.accepts_change(before.get(key), value)))
}

/// The fields every read gives, from the app's defaults where the file has no
/// valid one.
const REQUIRED: [&str; 2] = ["keyboardLayout", "autoAdvance"];

/// What a new settings file starts from: the app's defaults, so that the
/// first save does not pin others. The arguments are the app config's
/// `defaultKeyboardLayout` and `defaultAutoAdvance`.
pub fn new_settings_base(
    default_layout: Option<&Value>,
    default_auto_advance: Option<&Value>,
) -> PipetteSettings {
    let layout = js::string(default_layout).filter(|s| !s.is_empty()).cloned();
    let layout = Value::String(layout.unwrap_or_else(|| "qwerty".into()));
    let auto_advance = js::boolean(default_auto_advance).unwrap_or(true);
    PipetteSettings(IndexMap::from([
        ("_rev".into(), Some(js::num(1.0))),
        ("keyboardLayout".into(), Some(layout)),
        ("autoAdvance".into(), Some(Value::Bool(auto_advance))),
        ("layerNames".into(), Some(Value::Array(Vec::new()))),
    ]))
}

/// What a write at `now_ms` stores for `prefs`: `_updatedAt` at the end, and
/// `_rev` and `layerNames` when the settings have none.
pub fn settings_to_save(prefs: &PipetteSettings, now_ms: i64) -> PipetteSettings {
    let mut saved = prefs.clone();
    if saved.get("_rev").is_none() {
        saved.set("_rev", Some(js::num(1.0)));
    }
    if saved.get("layerNames").is_none() {
        saved.set("layerNames", Some(Value::Array(Vec::new())));
    }
    saved.0.shift_remove("_updatedAt");
    saved.set("_updatedAt", Some(js::text(&iso_8601_millis(now_ms))));
    saved
}

/// The change would put a value into the file that does not follow its rule,
/// or remove a field every file needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("Invalid settings")]
pub struct InvalidSettings;

/// Gives `settings` the required fields it lacks, from `defaults`. A stored
/// value is left as it is.
fn fill_required(settings: &mut PipetteSettings, defaults: &PipetteSettings) {
    for key in REQUIRED {
        if settings.get(key).is_none() {
            settings.set(key, defaults.get(key).cloned());
        }
    }
}

/// The text to write for a change of the file that holds `content`. The change
/// is made against the stored object, so what it does not change stays, and a
/// required field the file lacks is filled in. `new_file` is what a missing
/// file, or one that holds no object, starts from, and `patch` gives the
/// fields to change for those settings.
pub fn patch_settings_text(
    content: Option<&str>,
    new_file: impl FnOnce() -> PipetteSettings,
    patch: impl FnOnce(&PipetteSettings) -> Object,
    now_ms: i64,
) -> Result<String, InvalidSettings> {
    let defaults = new_file();
    let base = content.and_then(parse_pipette_settings).unwrap_or_else(|| defaults.clone());
    let patch = patch(&base);
    // What the merge does not show: a removal of a field the file lacks, and a
    // version the file does not take.
    let removes_required = REQUIRED.iter().any(|key| patch.get(key) == Some(&Value::Null));
    let odd_version = patch.get("_rev").is_some_and(|rev| *rev != Value::Null && *rev != js::num(1.0));
    let mut merged = merge_in(&base, &patch, &local_month(now_ms));
    if removes_required || odd_version || !is_acceptable_change(&base, &merged) {
        return Err(InvalidSettings);
    }
    fill_required(&mut merged, &defaults);
    Ok(settings_to_save(&merged, now_ms).to_json())
}
