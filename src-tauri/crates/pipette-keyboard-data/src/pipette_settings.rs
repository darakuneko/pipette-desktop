// SPDX-License-Identifier: GPL-2.0-or-later
//! The content rules of a keyboard's settings file,
//! `sync/keyboards/{uid}/pipette_settings.json`
//! (`src/shared/pipette-settings-normalize.ts`). The store reads and writes
//! the file as text.

use indexmap::IndexMap;
use pipette_js_json::{JsString, Object, Value};
use pipette_layout::ergonomics::{FingerType, is_pos_key};
use pipette_time::{date_string_ms, iso_8601_millis};

use crate::analyze_filters::{is_positive_int, is_valid_analyze_filter_settings};
use crate::js;

/// The settings fields a read keeps, in the order it keeps them.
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

fn is_string_array(value: &Value) -> bool {
    js::array(Some(value)).is_some_and(|items| items.iter().all(|v| js::string(Some(v)).is_some()))
}

fn is_finger_type(value: &Value) -> bool {
    js::string(Some(value)).and_then(|s| s.as_str()).and_then(FingerType::from_name).is_some()
}

fn is_iso_timestamp(value: Option<&Value>) -> bool {
    js::string(value).is_some_and(|s| !s.is_empty() && date_string_ms(s).is_some())
}

fn is_goal_history_entry(value: &Value) -> bool {
    value.as_object().is_some_and(|o| {
        is_positive_int(o.get("days"))
            && is_positive_int(o.get("keystrokes"))
            && is_iso_timestamp(o.get("effectiveFrom"))
    })
}

/// `check` of a property that is there and not null.
fn optional(object: &Object, key: &str, check: impl Fn(&Value) -> bool) -> bool {
    object.get(key).is_none_or(|v| *v == Value::Null || check(v))
}

fn is_valid_analyze(value: &Value) -> bool {
    if *value == Value::Null {
        return true;
    }
    let Some(o) = value.as_object() else { return false };
    let filters = |v: &Value| is_valid_analyze_filter_settings(Some(v));
    optional(o, "fingerAssignments", |assignments| {
        assignments.as_object().is_some_and(|a| {
            a.iter().all(|(key, finger)| is_pos_key(&key.to_string_lossy()) && is_finger_type(finger))
        })
    }) && optional(o, "goalDays", |v| is_positive_int(Some(v)))
        && optional(o, "goalKeystrokes", |v| is_positive_int(Some(v)))
        && optional(o, "goalHistory", |v| {
            js::array(Some(v)).is_some_and(|items| items.iter().all(is_goal_history_entry))
        })
        && optional(o, "filters", filters)
        && optional(o, "compareFilters", filters)
        && optional(o, "showBenchmark", |v| matches!(v, Value::Bool(_)))
}

fn is_valid_view_matrix(value: &Value) -> bool {
    if *value == Value::Null {
        return true;
    }
    let Some(o) = value.as_object() else { return false };
    let index = |v: Option<&Value>| js::number(v).is_some_and(|n| js::is_integer(n) && n >= 0.0);
    o.iter().all(|(key, cell)| {
        is_pos_key(&key.to_string_lossy())
            && cell.as_object().is_some_and(|c| index(c.get("row")) && index(c.get("col")))
    })
}

/// Whether `value` is one comparison baseline per condition key.
pub(crate) fn is_comparison_baselines(value: &Value) -> bool {
    value.as_object().is_some_and(|o| {
        o.iter().all(|(_, baseline)| {
            baseline.as_object().is_some_and(|b| {
                b.get("kind")
                    .is_some_and(|k| is_string_in(k, &["previous", "best", "average", "pinned", "off"]))
                    && optional(b, "pinnedDate", |v| js::string(Some(v)).is_some())
            })
        })
    })
}

/// Whether `value` is a settings file.
pub fn is_valid_prefs(value: &Value) -> bool {
    let Some(o) = value.as_object() else { return false };
    let boolean = |v: &Value| matches!(v, Value::Bool(_));
    let number = |v: &Value| matches!(v, Value::Number(_));
    let string = |v: &Value| matches!(v, Value::String(_));
    let plain = |v: &Value| v.as_object().is_some();
    let in_range =
        |v: &Value, min: f64, max: f64| js::number(Some(v)).is_some_and(|n| (min..=max).contains(&n));

    js::string(o.get("keyboardLayout")).is_some()
        && js::boolean(o.get("autoAdvance")).is_some()
        && o.get("layerNames").is_none_or(is_string_array)
        && optional(o, "typingTestResults", |v| matches!(v, Value::Array(_)))
        && optional(o, "typingTestConfig", plain)
        && optional(o, "typingTestMonkeytypeConfig", plain)
        && optional(o, "typingTestLanguage", string)
        && optional(o, "layerPanelOpen", boolean)
        && optional(o, "basicViewType", |v| is_string_in(v, &["ansi", "iso", "jis", "list", "keyboard"]))
        && optional(o, "splitKeyMode", |v| is_string_in(v, &["split", "flat"]))
        && optional(o, "quickSelect", boolean)
        && optional(o, "keymapScale", |v| in_range(v, 0.3, 2.0))
        && optional(o, "keyEditorZoom", |v| in_range(v, 50.0, 200.0))
        && optional(o, "typingTestViewOnly", boolean)
        && optional(o, "typingTestViewOnlyWindowSize", |v| {
            v.as_object().is_some_and(|size| {
                js::number(size.get("width")).is_some() && js::number(size.get("height")).is_some()
            })
        })
        && optional(o, "typingTestViewOnlyAlwaysOnTop", boolean)
        && optional(o, "typingTestViewOnlyOpacity", number)
        && optional(o, "typingTestMemory", plain)
        && optional(o, "typingTestDisplayLines", number)
        && optional(o, "typingTestFontSize", number)
        && optional(o, "typingTestHideKeymap", boolean)
        && optional(o, "typingTestHideStatsRow", boolean)
        && optional(o, "typingTestHideControls", boolean)
        && optional(o, "typingTestSaveUnnamed", boolean)
        && optional(o, "typingTestComparisonBaselines", is_comparison_baselines)
        && optional(o, "typingTestSettingsPanelOpen", boolean)
        && optional(o, "typingRecordEnabled", boolean)
        && optional(o, "typingSyncSpanDays", |v| matches!(js::number(Some(v)), Some(1.0 | 7.0 | 30.0 | 90.0)))
        && optional(o, "viewMode", |v| is_string_in(v, &VIEW_MODES))
        && o.get("analyze").is_none_or(is_valid_analyze)
        && o.get("viewMatrix").is_none_or(is_valid_view_matrix)
        && optional(o, "viewMatrixWires", boolean)
        && optional(o, "layerHoverPreview", boolean)
        && optional(o, "layerHoverPreviewDelayMs", number)
        && optional(o, "layerHoverAutoSwitch", boolean)
        && optional(o, "layerHoverAutoSwitchMs", number)
        && optional(o, "entryHoverPreview", boolean)
        && optional(o, "keycodeTabOrder", is_string_array)
        // Unlike the fields above, a null `_rev` is not accepted.
        && o.get("_rev").is_none_or(|v| js::number(Some(v)) == Some(1.0))
}

/// The settings of a keyboard. A field the settings do not have keeps a
/// place, so that setting it later writes it there and not at the end.
#[derive(Clone, Debug, PartialEq)]
pub struct PipetteSettings(IndexMap<JsString, Option<Value>>);

impl PipetteSettings {
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0.get(key).and_then(Option::as_ref)
    }

    /// Sets a field, or leaves it without a value.
    pub fn set(&mut self, key: &str, value: Option<Value>) {
        self.0.insert(key.into(), value);
    }

    /// The object `JSON.stringify` writes.
    pub fn to_value(&self) -> Value {
        let fields = self.0.iter().filter_map(|(k, v)| v.clone().map(|v| (k.clone(), v)));
        Value::Object(fields.collect())
    }

    /// The text of the settings file.
    pub fn to_json(&self) -> String {
        pipette_js_json::stringify(&self.to_value())
    }
}

/// The settings of a parsed file, or `None` when it is not valid. Only the
/// known fields are kept, except `_updatedAt`; `_rev` is 1 and a missing
/// `layerNames` is `[]`.
pub fn normalize_pipette_settings(parsed: &Value) -> Option<PipetteSettings> {
    let o = parsed.as_object().filter(|_| is_valid_prefs(parsed))?;
    let fields = FIELDS.iter().map(|&key| {
        let value = match key {
            "_rev" => Some(js::num(1.0)),
            "layerNames" => Some(o.get(key).cloned().unwrap_or_else(|| Value::Array(Vec::new()))),
            key => o.get(key).cloned(),
        };
        (JsString::from(key), value)
    });
    Some(PipetteSettings(fields.collect()))
}

/// The settings in a file's text, or `None` when it is not JSON or not valid.
pub fn parse_pipette_settings(raw: &str) -> Option<PipetteSettings> {
    normalize_pipette_settings(&pipette_js_json::parse(raw).ok()?)
}

/// `base.analyze` with the fields of `patch`, so that the writers of its
/// fields do not replace each other's.
pub fn merge_analyze(base: Option<&Value>, patch: &Object) -> Object {
    let mut merged = js::record(base).cloned().unwrap_or_default();
    for (key, value) in patch.iter() {
        merged.insert(key.clone(), value.clone());
    }
    merged
}

/// `base` with the fields of `patch`: a field the patch lacks stays, `null`
/// removes one, and `analyze` merges one level deeper.
pub fn merge_defined(base: &PipetteSettings, patch: &Object) -> PipetteSettings {
    let mut merged = base.clone();
    for (key, value) in patch.iter() {
        match value {
            Value::Null => {
                merged.0.shift_remove(key);
            }
            Value::Object(analyze) if *key == *"analyze" => {
                let analyze = merge_analyze(base.get("analyze"), analyze);
                merged.0.insert(key.clone(), Some(Value::Object(analyze)));
            }
            value => {
                merged.0.insert(key.clone(), Some(value.clone()));
            }
        }
    }
    merged
}

/// What a new settings file starts from: the app's defaults, so that the
/// first save does not pin others. The arguments are the app config's
/// `defaultKeyboardLayout` and `defaultAutoAdvance`.
pub fn new_settings_base(
    default_layout: Option<&Value>,
    default_auto_advance: Option<&Value>,
) -> PipetteSettings {
    let layout = js::string(default_layout).filter(|s| !s.is_empty()).cloned();
    let layout = Value::String(layout.unwrap_or_else(|| "qwerty".into()));
    PipetteSettings(IndexMap::from([
        ("_rev".into(), Some(js::num(1.0))),
        ("keyboardLayout".into(), Some(layout)),
        ("autoAdvance".into(), default_auto_advance.cloned()),
        ("layerNames".into(), Some(Value::Array(Vec::new()))),
    ]))
}

/// What a write at `now_ms` stores for `prefs`.
pub fn settings_to_save(prefs: &PipetteSettings, now_ms: i64) -> PipetteSettings {
    let mut saved = prefs.clone();
    saved.set("_rev", Some(js::num(1.0)));
    let names = saved.get("layerNames").filter(|v| **v != Value::Null).cloned();
    saved.set("layerNames", Some(names.unwrap_or_else(|| Value::Array(Vec::new()))));
    saved.set("_updatedAt", Some(js::text(&iso_8601_millis(now_ms))));
    saved
}
