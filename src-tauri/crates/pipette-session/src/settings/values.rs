// SPDX-License-Identifier: GPL-2.0-or-later
//! The settings of the connected keyboard as the session holds them
//! (`useDevicePrefs.ts` and `use-device-prefs-reload.ts`).

use std::fmt;
use std::sync::Arc;

use pipette_js_json::{JsString, Object, Value};
use pipette_keyboard_data::pipette_settings::{PipetteSettings, is_acceptable_change, merge_defined};
use pipette_keyboard_data::{DevicePrefsDefaults, ValidatedPrefs, validate_ipc_prefs};

use super::store::NewFileDefaults;
use crate::ports::AppSettings;

/// Fields a sync reload never touches: the view routing, the paused run, the
/// compact window's size, and the REC toggle, which another device must not
/// turn on.
const NEVER_RELOADED: [&str; 5] = [
    "viewMode",
    "typingTestViewOnly",
    "typingTestMemory",
    "typingTestViewOnlyWindowSize",
    "typingRecordEnabled",
];

/// A change of a keyboard's settings, made against the file as it is when it
/// is written.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingsChange {
    /// The fields given: `null` removes one.
    Fields(Object),
    /// One layer's name, leaving the others as the file has them.
    LayerName { layer: usize, name: JsString, layers: usize },
    /// The `analyze` object, made from the stored one.
    Analyze(AnalyzeUpdate),
    /// The field `key`, made from the stored one as `Analyze` makes its
    /// object. The typing test's results are changed so, one at a time, also
    /// for a keyboard that is no longer open.
    Field { key: &'static str, update: AnalyzeUpdate },
    /// `Fields` made while the settings shown were not the stored ones: a
    /// list or a map written whole is added to the stored one.
    OnStored(Object),
}

type MakeAnalyze = dyn Fn(Option<&Value>) -> Option<Value> + Send + Sync;

/// Makes the new `analyze` object from the stored one, `None` to change
/// nothing; a field the result lacks keeps its stored value. It is run on
/// what is shown and again for every write of the file, so it must depend on
/// its argument only (`AnalyzeFilters::write_back` of pipette-analyze does).
#[derive(Clone)]
pub struct AnalyzeUpdate(Arc<MakeAnalyze>);

impl AnalyzeUpdate {
    pub fn new(make: impl Fn(Option<&Value>) -> Option<Value> + Send + Sync + 'static) -> Self {
        Self(Arc::new(make))
    }
}

impl fmt::Debug for AnalyzeUpdate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AnalyzeUpdate")
    }
}

/// Equal when they are the same update.
impl PartialEq for AnalyzeUpdate {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// The patch of a field that `update` makes from the one `base` holds.
fn made(base: &PipetteSettings, key: &str, update: &AnalyzeUpdate) -> Object {
    let mut patch = Object::new();
    if let Some(value) = (update.0)(base.get(key)) {
        patch.insert(key, value);
    }
    patch
}

impl SettingsChange {
    /// The patch this change is for settings holding `base`.
    pub(crate) fn patch_for(&self, base: &PipetteSettings) -> Object {
        match self {
            Self::Fields(fields) => normalize_patch(fields),
            Self::LayerName { layer, name, layers } => {
                let mut names = match base.get("layerNames") {
                    Some(Value::Array(names)) => names.clone(),
                    _ => Vec::new(),
                };
                if names.len() < (*layers).max(layer + 1) {
                    names.resize((*layers).max(layer + 1), Value::from(""));
                }
                names[*layer] = Value::String(name.clone());
                let mut patch = Object::new();
                patch.insert("layerNames", Value::Array(names));
                patch
            }
            Self::Analyze(update) => made(base, "analyze", update),
            Self::Field { key, update } => made(base, key, update),
            Self::OnStored(fields) => added_to(base, normalize_patch(fields)),
        }
    }

    /// The change as it is made to settings that are not the stored ones.
    pub(crate) fn on_stored(self) -> Self {
        match self {
            Self::Fields(fields) => Self::OnStored(fields),
            other => other,
        }
    }

    pub(crate) fn apply_to_file(&self, file: &mut PipetteSettings) {
        *file = merge_defined(file, &self.patch_for(file));
    }
}

/// `patch` with each list or map added to the one `base` holds: the entries
/// of the view matrix and of the comparison conditions over the stored ones,
/// and a layer's name in place of the stored one, a layer without a name
/// keeping it. No entry therefore removes none; a `null` still removes the
/// field.
fn added_to(base: &PipetteSettings, mut patch: Object) -> Object {
    for key in ["viewMatrix", "typingTestComparisonBaselines"] {
        if let (Some(Value::Object(stored)), Some(Value::Object(changed))) = (base.get(key), patch.get(key)) {
            let mut all = stored.clone();
            for (entry, value) in changed.iter() {
                all.insert(entry.clone(), value.clone());
            }
            patch.insert(key, Value::Object(all));
        }
    }
    if let (Some(Value::Array(stored)), Some(Value::Array(changed))) =
        (base.get("layerNames"), patch.get("layerNames"))
    {
        let named = |name: &&Value| !matches!(name, Value::String(s) if s.is_empty());
        let names = (0..stored.len().max(changed.len()))
            .map(|i| {
                changed.get(i).filter(named).or_else(|| stored.get(i)).cloned().unwrap_or_else(|| "".into())
            })
            .collect();
        patch.insert("layerNames", Value::Array(names));
    }
    patch
}

/// What can hold back part of a sync reload while it is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReloadHold {
    /// The typing test mode: a changed config would restart the test.
    TypingTest,
    /// The key picker's tab reorder mode.
    KeycodeTabOrder,
}

impl ReloadHold {
    fn fields(self) -> &'static [&'static str] {
        match self {
            Self::TypingTest => &["typingTestConfig", "typingTestMonkeytypeConfig", "typingTestLanguage"],
            Self::KeycodeTabOrder => &["keycodeTabOrder"],
        }
    }
}

/// The app-wide values a keyboard without its own setting takes, and those a
/// new settings file starts from.
pub fn app_defaults(app: &dyn AppSettings) -> (DevicePrefsDefaults, NewFileDefaults) {
    let text = |key: &str, default: &str| {
        app.get(key)
            .and_then(|v| v.as_str().filter(|s| !s.is_empty()).map(str::to_owned))
            .unwrap_or_else(|| default.to_owned())
    };
    let flag = |key: &str, default: bool| match app.get(key) {
        Some(Value::Bool(b)) => b,
        _ => default,
    };
    let prefs = DevicePrefsDefaults {
        keyboard_layout: text("defaultKeyboardLayout", "qwerty").as_str().into(),
        auto_advance: flag("defaultAutoAdvance", true),
        layer_panel_open: flag("defaultLayerPanelOpen", true),
        basic_view_type: text("defaultBasicViewType", "ansi"),
        split_key_mode: text("defaultSplitKeyMode", "split"),
        quick_select: flag("defaultQuickSelect", false),
    };
    let new_file = NewFileDefaults {
        keyboard_layout: app.get("defaultKeyboardLayout"),
        auto_advance: Some(Value::Bool(prefs.auto_advance)),
    };
    (prefs, new_file)
}

/// Rounds `value` to whole ms inside the range; anything that is not a finite
/// number is the default.
fn clamp_ms(value: &Value, min: f64, max: f64, default: f64) -> f64 {
    match value {
        Value::Number(n) if n.is_finite() => (n + 0.5).floor().clamp(min, max),
        _ => default,
    }
}

/// The values the settings' setters store for what they are given.
fn normalize_patch(patch: &Object) -> Object {
    let mut out = patch.clone();
    let mut set = |key: &str, map: &dyn Fn(&Value) -> Value| {
        if let Some(value) = patch.get(key).filter(|v| **v != Value::Null) {
            out.insert(key, map(value));
        }
    };
    set("keymapScale", &|v| match v {
        Value::Number(n) => Value::Number((n.clamp(0.3, 2.0) * 10.0 + 0.5).floor() / 10.0),
        other => other.clone(),
    });
    set("keyEditorZoom", &|v| match v {
        Value::Number(n) if n.is_finite() => Value::Number((n + 0.5).floor().clamp(50.0, 200.0)),
        other => other.clone(),
    });
    set("layerHoverPreviewDelayMs", &|v| Value::Number(clamp_ms(v, 0.0, 2000.0, 300.0)));
    set("layerHoverAutoSwitchMs", &|v| Value::Number(clamp_ms(v, 300.0, 5000.0, 1000.0)));
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct KeyboardSettings {
    /// The keyboard whose file the values are of.
    pub uid: String,
    /// The file's object, or what a new file would start from, as stored: a
    /// reader that needs valid values takes `values.readable()`.
    pub values: PipetteSettings,
    /// The values as the app uses them: every field has one.
    pub prefs: ValidatedPrefs,
    /// The file could not be read: what is shown is the defaults and the
    /// changes made since, not what is stored.
    pub unread: bool,
}

impl KeyboardSettings {
    /// The settings of `file`, or the defaults without one.
    pub fn new(
        uid: &str,
        file: Option<PipetteSettings>,
        defaults: &DevicePrefsDefaults,
        new_file: &NewFileDefaults,
    ) -> Option<Self> {
        let values = file.unwrap_or_else(|| {
            let mut base = new_file.settings();
            base.set("keyboardLayout", Some(Value::String(defaults.keyboard_layout.clone())));
            base.set("autoAdvance", Some(Value::Bool(defaults.auto_advance)));
            base
        });
        let prefs = validate_ipc_prefs(Some(&values.to_value()), defaults)?;
        Some(Self { uid: uid.to_owned(), values, prefs, unread: false })
    }

    /// Applies a change to what is shown. `None`, with nothing changed, when
    /// the change brings in a value that does not follow its field's rule.
    pub fn apply(&mut self, change: &SettingsChange, defaults: &DevicePrefsDefaults) -> Option<()> {
        let merged = merge_defined(&self.values, &change.patch_for(&self.values));
        if !is_acceptable_change(&self.values, &merged) {
            return None;
        }
        self.prefs = validate_ipc_prefs(Some(&merged.to_value()), defaults)?;
        self.values = merged;
        Some(())
    }

    /// Takes the values of a file a sync merge wrote, except the session
    /// fields and the held ones. Returns whether a held field differs from
    /// the file.
    pub fn reload(
        &mut self,
        file: &PipetteSettings,
        holds: &[ReloadHold],
        defaults: &DevicePrefsDefaults,
    ) -> bool {
        let mut values = file.clone();
        let mut held_differs = false;
        for &hold in holds {
            for &key in hold.fields() {
                held_differs |= file.get(key) != self.values.get(key);
                values.set(key, self.values.get(key).cloned());
            }
        }
        for key in NEVER_RELOADED {
            values.set(key, self.values.get(key).cloned());
        }
        if let Some(prefs) = validate_ipc_prefs(Some(&values.to_value()), defaults) {
            self.prefs = prefs;
            self.values = values;
        }
        held_differs
    }
}
