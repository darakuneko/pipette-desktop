// SPDX-License-Identifier: GPL-2.0-or-later
//! The content rules of a keyboard's settings file,
//! `sync/keyboards/{uid}/pipette_settings.json`
//! (`src/shared/pipette-settings-normalize.ts`). The store reads and writes
//! the file as text.
//!
//! Any JSON object is a settings file. A field that does not follow its rule
//! reads as its default, by itself, and keeps its stored value in the file
//! until it is changed; so does an entry of a collection, which reads as
//! absent. Unknown properties stay at every level.

mod analyze_filters;
mod rule;

use indexmap::IndexMap;
use pipette_js_json::{JsString, Object, Value};
use pipette_layout::ergonomics::{FingerType, is_pos_key};
use pipette_time::{date_string_ms, iso_8601_millis};

use crate::js;
use analyze_filters::{FILTERS, is_positive_int};
use rule::{Rule, readable_object};

/// The fields of a settings file, in the order the TypeScript writes them.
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

fn array(value: &Value) -> bool {
    or_null(value, |v| matches!(v, Value::Array(_)))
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

/// Whether `value` is one comparison baseline per condition key.
pub(crate) fn is_comparison_baselines(value: &Value) -> bool {
    value.as_object().is_some_and(|o| o.iter().all(|(_, baseline)| is_comparison_baseline(baseline)))
}

use Rule::{Field, Items, List, Map, Section};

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
    ("typingTestResults", Field(array)),
    ("typingTestConfig", Field(object)),
    ("typingTestMonkeytypeConfig", Field(object)),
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

/// Whether `value` is a settings file the TypeScript reads.
pub fn is_valid_prefs(value: &Value) -> bool {
    value.as_object().is_some_and(|o| {
        o.contains_key("keyboardLayout")
            && o.contains_key("autoAdvance")
            && RULES.iter().all(|(key, rule)| o.get(key).is_none_or(|v| rule.accepts(v)))
    })
}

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

/// Where a property stands among the others of a file the TypeScript writes;
/// `None` for one it does not write.
fn rank(key: &JsString) -> Option<usize> {
    if *key == *"_updatedAt" {
        return Some(FIELDS.len());
    }
    FIELDS.iter().position(|&field| *key == *field)
}

/// The settings in a parsed file, or `None` when it is no object. The stored
/// properties keep their order; a field the file does not have gets its place
/// before the first property that follows it in the fields' order.
pub fn settings_of_value(parsed: &Value) -> Option<PipetteSettings> {
    let o = parsed.as_object()?;
    let mut fields: IndexMap<JsString, Option<Value>> =
        o.iter().map(|(k, v)| (k.clone(), Some(v.clone()))).collect();
    for (new, &field) in FIELDS.iter().enumerate() {
        if fields.contains_key(field) {
            continue;
        }
        let at = fields.keys().position(|held| rank(held).is_some_and(|held| held > new));
        let at = at.unwrap_or(fields.len());
        fields.shift_insert(at, field.into(), None);
    }
    Some(PipetteSettings(fields))
}

/// The settings in a file's text, or `None` when it is not JSON or no object.
pub fn parse_pipette_settings(raw: &str) -> Option<PipetteSettings> {
    settings_of_value(&pipette_js_json::parse(raw).ok()?)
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
/// removes one, and `analyze` merges one level deeper. A collection the patch
/// replaces keeps the entries of `base` that cannot be read.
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
    for &(key, ref rule) in RULES {
        if let (true, Some(before), Some(Some(after))) =
            (patch.contains_key(key), base.get(key), merged.0.get_mut(key))
        {
            rule.keep_unread(before, after);
        }
    }
    merged
}

/// Whether the change from `before` to `after` can be written: what it brings
/// in follows the rules, while what was already stored may stay as it is.
pub fn is_acceptable_change(before: &PipetteSettings, after: &PipetteSettings) -> bool {
    let required = ["keyboardLayout", "autoAdvance"];
    required.iter().all(|key| after.get(key).is_some() || before.get(key).is_none())
        && RULES
            .iter()
            .all(|(key, rule)| after.get(key).is_none_or(|value| rule.accepts_change(before.get(key), value)))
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

/// What a write at `now_ms` stores for `prefs`: `_updatedAt`, and `_rev` and
/// `layerNames` when the settings have none.
pub fn settings_to_save(prefs: &PipetteSettings, now_ms: i64) -> PipetteSettings {
    let mut saved = prefs.clone();
    if saved.get("_rev").is_none() {
        saved.set("_rev", Some(js::num(1.0)));
    }
    if saved.get("layerNames").is_none() {
        saved.set("layerNames", Some(Value::Array(Vec::new())));
    }
    saved.set("_updatedAt", Some(js::text(&iso_8601_millis(now_ms))));
    saved
}

/// The change would put a value into the file that does not follow its rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("Invalid settings")]
pub struct InvalidSettings;

/// Gives `settings` the fields the TypeScript cannot read a file without, from
/// `defaults` where they are there. A stored value is left as it is.
fn fill_required(settings: &mut PipetteSettings, defaults: &PipetteSettings) {
    let fallbacks = [("keyboardLayout", js::text("qwerty")), ("autoAdvance", Value::Bool(true))];
    for (key, fallback) in fallbacks {
        if settings.get(key).is_none() {
            settings.set(key, Some(defaults.get(key).cloned().unwrap_or(fallback)));
        }
    }
}

/// The text to write for a change of the file that holds `content`. The change
/// is made against the stored object, so everything else stays as it is, and a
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
    let mut merged = merge_defined(&base, &patch(&base));
    if !is_acceptable_change(&base, &merged) {
        return Err(InvalidSettings);
    }
    fill_required(&mut merged, &defaults);
    Ok(settings_to_save(&merged, now_ms).to_json())
}
