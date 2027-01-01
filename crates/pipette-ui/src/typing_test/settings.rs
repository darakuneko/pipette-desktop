// SPDX-License-Identifier: GPL-2.0-or-later
//! The keyboard's settings of the typing test: what the screen reads of them
//! and how it writes them.

use pipette_js_json::{Object, Value};
use pipette_keyboard_data::ValidatedPrefs;
use pipette_session::SessionHandle;
use pipette_typing_test::config::{DEFAULT_DISPLAY_LINES, DEFAULT_FONT_SIZE, TypingTestConfig};
use pipette_typing_test::memory::TypingTestMemory;
use pipette_typing_test::results::TypingTestResult;

use super::screen::TypingOptions;

/// Writes fields of a keyboard's settings; `null` removes one. A field's
/// unknown keys in the file stay.
pub trait TypingSettings: Send + Sync {
    fn patch(&self, uid: &str, fields: Object);
}

impl TypingSettings for SessionHandle {
    fn patch(&self, uid: &str, fields: Object) {
        // The session logs a write that fails and shows the file as it is.
        drop(self.patch_settings(uid, fields));
    }
}

/// The typing test's part of a keyboard's settings.
#[derive(Debug, Clone, PartialEq)]
pub struct TypingPrefs {
    pub config: TypingTestConfig,
    /// The last words, time or quote config, taken up again on leaving an
    /// imported or sentence text.
    pub monkeytype_config: Option<TypingTestConfig>,
    pub language: String,
    /// The saved results, newest first.
    pub history: Vec<TypingTestResult>,
    /// The paused test.
    pub memory: Option<TypingTestMemory>,
    /// The comparison baseline of each condition.
    pub baselines: Object,
    pub lines: u32,
    pub font_size: f32,
    pub show_keymap: bool,
    pub show_stats: bool,
    pub show_controls: bool,
    pub save_unnamed: bool,
    pub panel_open: bool,
}

/// The settings of a keyboard that has none.
impl Default for TypingPrefs {
    fn default() -> Self {
        Self {
            config: TypingTestConfig::default(),
            monkeytype_config: None,
            language: pipette_typing_test::config::DEFAULT_LANGUAGE.to_owned(),
            history: Vec::new(),
            memory: None,
            baselines: Object::new(),
            lines: DEFAULT_DISPLAY_LINES as u32,
            font_size: DEFAULT_FONT_SIZE as f32,
            show_keymap: true,
            show_stats: true,
            show_controls: true,
            save_unnamed: true,
            panel_open: true,
        }
    }
}

impl TypingPrefs {
    pub fn read(prefs: &ValidatedPrefs) -> Self {
        let config = |value: &Option<Value>| value.as_ref().and_then(TypingTestConfig::from_value);
        let language = prefs.typing_test_language.as_ref().map(|l| l.to_string_lossy().into_owned());
        let baselines = match &prefs.typing_test_comparison_baselines {
            Value::Object(object) => object.clone(),
            _ => Object::new(),
        };
        Self {
            config: config(&prefs.typing_test_config).unwrap_or_default(),
            monkeytype_config: config(&prefs.typing_test_monkeytype_config),
            language: language.unwrap_or_else(|| pipette_typing_test::config::DEFAULT_LANGUAGE.to_owned()),
            history: prefs.typing_test_results.iter().filter_map(TypingTestResult::from_value).collect(),
            memory: prefs.typing_test_memory.as_ref().and_then(TypingTestMemory::from_value),
            baselines,
            lines: prefs.typing_test_display_lines as u32,
            font_size: prefs.typing_test_font_size as f32,
            show_keymap: !prefs.typing_test_hide_keymap,
            show_stats: !prefs.typing_test_hide_stats_row,
            show_controls: !prefs.typing_test_hide_controls,
            save_unnamed: prefs.typing_test_save_unnamed,
            panel_open: prefs.typing_test_settings_panel_open,
        }
    }

    /// The options of the screen these settings ask for.
    pub fn options(&self, mut base: TypingOptions) -> TypingOptions {
        base.lines = self.lines;
        base.font_size = self.font_size;
        base.show_keymap = self.show_keymap;
        base.show_stats = self.show_stats;
        base.show_controls = self.show_controls;
        base.host.save_unnamed = self.save_unnamed;
        base
    }
}

/// A patch of one field.
pub(super) fn field(key: &str, value: impl Into<Value>) -> Object {
    let mut fields = Object::new();
    fields.insert(key, value.into());
    fields
}
