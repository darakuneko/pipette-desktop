// SPDX-License-Identifier: GPL-2.0-or-later
//! The settings of a keyboard as the app uses them
//! (`src/renderer/hooks/device-prefs-validate.ts`): every field has a value
//! the app can show.

mod typing_test;

use pipette_js_json::{JsString, Object, Value};

use crate::js;
use crate::pipette_settings::{VIEW_MODES, is_comparison_baselines};

/// The app-wide values a keyboard without its own setting takes.
#[derive(Clone, Debug, PartialEq)]
pub struct DevicePrefsDefaults {
    pub keyboard_layout: JsString,
    pub auto_advance: bool,
    pub layer_panel_open: bool,
    pub basic_view_type: String,
    pub split_key_mode: String,
    pub quick_select: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ValidatedPrefs {
    pub keyboard_layout: JsString,
    pub auto_advance: bool,
    pub layer_panel_open: bool,
    /// `ansi`, `iso`, `jis` or `list`, or the default given.
    pub basic_view_type: String,
    /// `split` or `flat`, or the default given.
    pub split_key_mode: String,
    pub quick_select: bool,
    pub keymap_scale: f64,
    pub layer_names: Vec<JsString>,
    pub typing_test_results: Vec<Value>,
    pub typing_test_config: Option<Value>,
    pub typing_test_monkeytype_config: Option<Value>,
    pub typing_test_language: Option<JsString>,
    pub typing_test_view_only: bool,
    /// Width and height.
    pub typing_test_view_only_window_size: Option<(f64, f64)>,
    pub typing_test_view_only_always_on_top: bool,
    pub typing_test_view_only_opacity: f64,
    pub typing_test_memory: Option<Value>,
    pub typing_test_display_lines: f64,
    pub typing_test_font_size: f64,
    pub typing_test_hide_keymap: bool,
    pub typing_test_hide_stats_row: bool,
    pub typing_test_hide_controls: bool,
    pub typing_test_save_unnamed: bool,
    /// One comparison baseline per condition key.
    pub typing_test_comparison_baselines: Value,
    pub typing_test_settings_panel_open: bool,
    pub typing_record_enabled: bool,
    pub view_mode: &'static str,
    pub key_editor_zoom: Option<f64>,
    /// As the file has it; the store's rules check it.
    pub view_matrix: Option<Value>,
    pub view_matrix_wires: bool,
    pub layer_hover_preview: bool,
    pub layer_hover_preview_delay_ms: f64,
    pub layer_hover_auto_switch: bool,
    pub layer_hover_auto_switch_ms: f64,
    pub entry_hover_preview: bool,
    pub keycode_tab_order: Option<Vec<JsString>>,
}

impl ValidatedPrefs {
    /// The object the TypeScript returns, without its undefined properties.
    pub fn to_value(&self) -> Value {
        let boolean = |b: bool| Some(Value::Bool(b));
        let number = |n: f64| Some(js::num(n));
        let string = |s: &JsString| Value::String(s.clone());
        let strings = |v: &[JsString]| Value::Array(v.iter().map(string).collect());
        let size = self.typing_test_view_only_window_size.map(|(width, height)| {
            Value::Object(js::object([("width", number(width)), ("height", number(height))]))
        });
        let object: Object = js::object([
            ("keyboardLayout", Some(string(&self.keyboard_layout))),
            ("autoAdvance", boolean(self.auto_advance)),
            ("layerPanelOpen", boolean(self.layer_panel_open)),
            ("basicViewType", Some(js::text(&self.basic_view_type))),
            ("splitKeyMode", Some(js::text(&self.split_key_mode))),
            ("quickSelect", boolean(self.quick_select)),
            ("keymapScale", number(self.keymap_scale)),
            ("layerNames", Some(strings(&self.layer_names))),
            ("typingTestResults", Some(Value::Array(self.typing_test_results.clone()))),
            ("typingTestConfig", self.typing_test_config.clone()),
            ("typingTestMonkeytypeConfig", self.typing_test_monkeytype_config.clone()),
            ("typingTestLanguage", self.typing_test_language.as_ref().map(string)),
            ("typingTestViewOnly", boolean(self.typing_test_view_only)),
            ("typingTestViewOnlyWindowSize", size),
            ("typingTestViewOnlyAlwaysOnTop", boolean(self.typing_test_view_only_always_on_top)),
            ("typingTestViewOnlyOpacity", number(self.typing_test_view_only_opacity)),
            ("typingTestMemory", self.typing_test_memory.clone()),
            ("typingTestDisplayLines", number(self.typing_test_display_lines)),
            ("typingTestFontSize", number(self.typing_test_font_size)),
            ("typingTestHideKeymap", boolean(self.typing_test_hide_keymap)),
            ("typingTestHideStatsRow", boolean(self.typing_test_hide_stats_row)),
            ("typingTestHideControls", boolean(self.typing_test_hide_controls)),
            ("typingTestSaveUnnamed", boolean(self.typing_test_save_unnamed)),
            ("typingTestComparisonBaselines", Some(self.typing_test_comparison_baselines.clone())),
            ("typingTestSettingsPanelOpen", boolean(self.typing_test_settings_panel_open)),
            ("typingRecordEnabled", boolean(self.typing_record_enabled)),
            ("viewMode", Some(js::text(self.view_mode))),
            ("keyEditorZoom", self.key_editor_zoom.map(js::num)),
            ("viewMatrix", self.view_matrix.clone()),
            ("viewMatrixWires", boolean(self.view_matrix_wires)),
            ("layerHoverPreview", boolean(self.layer_hover_preview)),
            ("layerHoverPreviewDelayMs", number(self.layer_hover_preview_delay_ms)),
            ("layerHoverAutoSwitch", boolean(self.layer_hover_auto_switch)),
            ("layerHoverAutoSwitchMs", number(self.layer_hover_auto_switch_ms)),
            ("entryHoverPreview", boolean(self.entry_hover_preview)),
            ("keycodeTabOrder", self.keycode_tab_order.as_deref().map(strings)),
        ]);
        Value::Object(object)
    }
}

/// Whole milliseconds inside `min..=max`; `default` for what is not a finite
/// number.
fn clamp_ms(raw: Option<&Value>, min: f64, max: f64, default: f64) -> f64 {
    match js::number(raw).filter(|n| n.is_finite()) {
        Some(n) => js::round(n).clamp(min, max),
        None => default,
    }
}

/// The string ids in their saved order, without repeats. Unknown ids stay, so
/// that a later save writes them back.
fn keycode_tab_order(raw: Option<&Value>) -> Option<Vec<JsString>> {
    let mut ids: Vec<JsString> = Vec::new();
    for id in js::array(raw)?.iter().filter_map(|v| js::string(Some(v))) {
        if !ids.contains(id) {
            ids.push(id.clone());
        }
    }
    (!ids.is_empty()).then_some(ids)
}

fn window_size(raw: Option<&Value>) -> Option<(f64, f64)> {
    let o = js::record(raw)?;
    let width = js::number(o.get("width"))?;
    let height = js::number(o.get("height"))?;
    (width > 0.0 && height > 0.0).then_some((width, height))
}

/// The settings of a keyboard from its file's object, or `None` when there is
/// none with a layout or an auto advance value.
pub fn validate_ipc_prefs(data: Option<&Value>, defaults: &DevicePrefsDefaults) -> Option<ValidatedPrefs> {
    let data = data.filter(|d| d.is_truthy())?;
    let get = |key: &str| js::property(Some(data), key);
    let boolean = |key: &str| js::boolean(get(key));
    let layout = js::string(get("keyboardLayout")).filter(|s| !s.is_empty()).cloned();
    let auto_advance = boolean("autoAdvance");
    if layout.is_none() && auto_advance.is_none() {
        return None;
    }

    let one_of = |key: &str, options: &[&str]| {
        js::string(get(key)).and_then(|s| s.as_str()).filter(|s| options.contains(s)).map(str::to_owned)
    };
    let basic_view_type = if one_of("basicViewType", &["keyboard"]).is_some() {
        Some("ansi".to_owned())
    } else {
        one_of("basicViewType", &["ansi", "iso", "jis", "list"])
    };
    let keymap_scale = js::number(get("keymapScale"))
        .filter(|n| (0.3..=2.0).contains(n))
        .map_or(1.0, |n| js::round(n * 10.0) / 10.0);
    let layer_names = js::array(get("layerNames"))
        .map(|names| names.iter().filter_map(|v| js::string(Some(v))).cloned().collect())
        .unwrap_or_default();

    let typing_test_config = typing_test::config(get("typingTestConfig"));
    // A config of mode `viewOnly` is the older form of the view-only flag.
    let view_only_mode = typing_test_config.is_none()
        && js::property(get("typingTestConfig"), "mode").is_some_and(|m| *m == js::text("viewOnly"));
    let view_mode = one_of("viewMode", &VIEW_MODES)
        .and_then(|mode| VIEW_MODES.into_iter().find(|m| *m == mode))
        .unwrap_or("editor");

    Some(ValidatedPrefs {
        keyboard_layout: layout.unwrap_or_else(|| defaults.keyboard_layout.clone()),
        auto_advance: auto_advance.unwrap_or(defaults.auto_advance),
        layer_panel_open: boolean("layerPanelOpen").unwrap_or(defaults.layer_panel_open),
        basic_view_type: basic_view_type.unwrap_or_else(|| defaults.basic_view_type.clone()),
        split_key_mode: one_of("splitKeyMode", &["split", "flat"])
            .unwrap_or_else(|| defaults.split_key_mode.clone()),
        quick_select: boolean("quickSelect").unwrap_or(defaults.quick_select),
        keymap_scale,
        layer_names,
        typing_test_results: typing_test::results(get("typingTestResults")),
        typing_test_monkeytype_config: typing_test::monkeytype_config(get("typingTestMonkeytypeConfig")),
        typing_test_config,
        typing_test_language: js::string(get("typingTestLanguage")).filter(|s| !s.is_empty()).cloned(),
        typing_test_view_only: view_only_mode || boolean("typingTestViewOnly") == Some(true),
        typing_test_view_only_window_size: window_size(get("typingTestViewOnlyWindowSize")),
        typing_test_view_only_always_on_top: boolean("typingTestViewOnlyAlwaysOnTop") == Some(true),
        typing_test_view_only_opacity: js::number(get("typingTestViewOnlyOpacity"))
            .filter(|n| n.is_finite())
            .map_or(1.0, |n| n.clamp(0.5, 1.0)),
        typing_test_memory: typing_test::memory(get("typingTestMemory")),
        typing_test_display_lines: js::number(get("typingTestDisplayLines"))
            .map_or(4.0, |n| js::round(n).clamp(1.0, 10.0)),
        typing_test_font_size: js::number(get("typingTestFontSize"))
            .map_or(24.0, |n| (js::round(n / 2.0) * 2.0).clamp(14.0, 48.0)),
        typing_test_hide_keymap: boolean("typingTestHideKeymap") == Some(true),
        typing_test_hide_stats_row: boolean("typingTestHideStatsRow") == Some(true),
        typing_test_hide_controls: boolean("typingTestHideControls") == Some(true),
        typing_test_save_unnamed: boolean("typingTestSaveUnnamed") != Some(false),
        typing_test_comparison_baselines: get("typingTestComparisonBaselines")
            .filter(|v| is_comparison_baselines(v))
            .cloned()
            .unwrap_or_else(|| Value::Object(Object::new())),
        typing_test_settings_panel_open: boolean("typingTestSettingsPanelOpen").unwrap_or(true),
        typing_record_enabled: boolean("typingRecordEnabled") == Some(true),
        view_mode,
        key_editor_zoom: js::number(get("keyEditorZoom")).map(|n| js::round(n).clamp(50.0, 200.0)),
        view_matrix: get("viewMatrix").cloned(),
        view_matrix_wires: boolean("viewMatrixWires") == Some(true),
        layer_hover_preview: boolean("layerHoverPreview") != Some(false),
        layer_hover_preview_delay_ms: clamp_ms(get("layerHoverPreviewDelayMs"), 0.0, 2000.0, 300.0),
        layer_hover_auto_switch: boolean("layerHoverAutoSwitch") == Some(true),
        layer_hover_auto_switch_ms: clamp_ms(get("layerHoverAutoSwitchMs"), 300.0, 5000.0, 1000.0),
        entry_hover_preview: boolean("entryHoverPreview") != Some(false),
        keycode_tab_order: keycode_tab_order(get("keycodeTabOrder")),
    })
}
