// SPDX-License-Identifier: GPL-2.0-or-later
//! What the app holds of a keyboard, and the files made of it
//! (`serialize` and `serializeVialGui` of `useKeyboardPersistence.ts`, and
//! the helpers that read the same state).

use pipette_js_json::{JsString, Object, Value};
use pipette_keycodes::KeycodeTable;
use pipette_vial::LoadedKeyboard;

use crate::entries::{alt_repeat_key_value, combo_value, key_override_value, tap_dance_value};
use crate::js;
use crate::keymap_export::{KeymapExportError, KeymapExportInput, generate_keymap_c};
use crate::macros::{
    MacroAction, buffer_from_bytes, deserialize_all_macros, macro_actions_to_value, vial_gui_macro_value,
};
use crate::vil_compat::{VialGuiError, VilExportContext, vil_to_vial_gui_json};
use crate::vil_file::{VILFILE_CURRENT_VERSION, VilFile};
use crate::vil_macros::numbers;

/// The state of a keyboard, a dummy or a `.pipette` file. Keycodes and
/// entries are JSON numbers and objects, as a file holds them.
#[derive(Clone, Debug, PartialEq)]
pub struct KeyboardData {
    /// No device is behind the values.
    pub is_dummy: bool,
    /// -1 when not known.
    pub via_protocol: f64,
    pub vial_protocol: f64,
    pub uid: JsString,
    pub definition: Option<Value>,
    pub layers: u32,
    pub rows: f64,
    pub cols: f64,
    /// `"layer,row,col"` to keycode.
    pub keymap: Object,
    /// `"layer,index,direction"` to keycode.
    pub encoder_layout: Object,
    pub encoder_count: u32,
    pub layout_options: f64,
    pub macro_count: usize,
    pub macro_buffer_size: usize,
    pub macro_buffer: Vec<f64>,
    /// The macros the editor saved, when it did.
    pub parsed_macros: Option<Vec<Vec<MacroAction>>>,
    pub tap_dance_entries: Vec<Value>,
    pub combo_entries: Vec<Value>,
    pub key_override_entries: Vec<Value>,
    pub alt_repeat_key_entries: Vec<Value>,
    pub feature_flags: f64,
    pub supported_qsids: Vec<f64>,
    /// `qsid` to its value bytes.
    pub qmk_settings_values: Object,
    pub layer_names: Vec<JsString>,
    /// `None` when the unlock status is not known.
    pub unlocked: Option<bool>,
}

impl Default for KeyboardData {
    /// No keyboard.
    fn default() -> Self {
        Self {
            is_dummy: false,
            via_protocol: -1.0,
            vial_protocol: -1.0,
            uid: "0x0".into(),
            definition: None,
            layers: 0,
            rows: 0.0,
            cols: 0.0,
            keymap: Object::new(),
            encoder_layout: Object::new(),
            encoder_count: 0,
            layout_options: -1.0,
            macro_count: 0,
            macro_buffer_size: 0,
            macro_buffer: Vec::new(),
            parsed_macros: None,
            tap_dance_entries: Vec::new(),
            combo_entries: Vec::new(),
            key_override_entries: Vec::new(),
            alt_repeat_key_entries: Vec::new(),
            feature_flags: 0.0,
            supported_qsids: Vec::new(),
            qmk_settings_values: Object::new(),
            layer_names: Vec::new(),
            unlocked: None,
        }
    }
}

impl From<&LoadedKeyboard> for KeyboardData {
    /// The layer names are empty: they come from the keyboard's settings.
    fn from(loaded: &LoadedKeyboard) -> Self {
        let mut keymap = Object::new();
        let mut encoder_layout = Object::new();
        for layer in 0..loaded.layers {
            for row in 0..loaded.rows {
                for col in 0..loaded.cols {
                    if let Some(code) = loaded.keycode(layer, row, col) {
                        keymap.insert(format!("{layer},{row},{col}"), js::num(f64::from(code)));
                    }
                }
            }
            for index in 0..loaded.encoder_count {
                if let Some(codes) = loaded.encoder(layer, index) {
                    for (direction, code) in codes.into_iter().enumerate() {
                        let key = format!("{layer},{index},{direction}");
                        encoder_layout.insert(key, js::num(f64::from(code)));
                    }
                }
            }
        }
        let qmk_settings_values = loaded
            .qmk_settings_values
            .iter()
            .map(|(qsid, bytes)| (qsid.to_string(), numbers(&buffer_from_bytes(bytes))))
            .collect();
        Self {
            is_dummy: loaded.is_dummy,
            via_protocol: loaded.via_protocol.map_or(-1.0, f64::from),
            vial_protocol: loaded.vial_protocol.map_or(-1.0, f64::from),
            uid: loaded.uid.as_str().into(),
            definition: Some(loaded.definition.value.clone()),
            layers: u32::from(loaded.layers),
            rows: f64::from(loaded.rows),
            cols: f64::from(loaded.cols),
            keymap,
            encoder_layout,
            encoder_count: loaded.encoder_count,
            layout_options: f64::from(loaded.layout_options),
            macro_count: usize::from(loaded.macro_count),
            macro_buffer_size: usize::from(loaded.macro_buffer_size),
            macro_buffer: buffer_from_bytes(&loaded.macro_buffer),
            parsed_macros: None,
            tap_dance_entries: loaded.tap_dance_entries.iter().map(tap_dance_value).collect(),
            combo_entries: loaded.combo_entries.iter().map(combo_value).collect(),
            key_override_entries: loaded.key_override_entries.iter().map(key_override_value).collect(),
            alt_repeat_key_entries: loaded.alt_repeat_key_entries.iter().map(alt_repeat_key_value).collect(),
            feature_flags: f64::from(loaded.dynamic_counts.feature_flags),
            supported_qsids: loaded.supported_qsids.iter().map(|&q| f64::from(q)).collect(),
            qmk_settings_values,
            layer_names: vec![JsString::from(""); usize::from(loaded.layers)],
            unlocked: loaded.unlock_status.as_ref().map(|s| s.unlocked),
        }
    }
}

impl KeyboardData {
    /// The macros as actions: those the editor saved, or the buffer read;
    /// `None` while there is neither.
    pub fn macros(&self) -> Option<Vec<Vec<MacroAction>>> {
        if self.parsed_macros.is_some() {
            return self.parsed_macros.clone();
        }
        (self.macro_count > 0)
            .then(|| deserialize_all_macros(&self.macro_buffer, self.vial_protocol, self.macro_count))
    }

    /// Each macro of the state as `value` makes its JSON actions.
    fn macro_json(
        &self,
        table: &KeycodeTable,
        value: fn(&[MacroAction], &KeycodeTable) -> Value,
    ) -> Vec<Value> {
        let actions = self.parsed_macros.clone().unwrap_or_else(|| {
            deserialize_all_macros(&self.macro_buffer, self.vial_protocol, self.macro_count)
        });
        actions.iter().map(|m| value(m, table)).collect()
    }

    /// The `.pipette` file of the state, with keycode names of `table`.
    pub fn serialize(&self, table: &KeycodeTable) -> VilFile {
        let list = |items: &[Value]| Some(Value::Array(items.to_vec()));
        let names = self.layer_names.iter().map(|n| Value::String(n.clone())).collect();
        VilFile::from_object(js::object([
            ("version", Some(js::num(f64::from(VILFILE_CURRENT_VERSION)))),
            ("uid", Some(Value::String(self.uid.clone()))),
            ("keymap", Some(Value::Object(self.keymap.clone()))),
            ("encoderLayout", Some(Value::Object(self.encoder_layout.clone()))),
            ("macros", Some(numbers(&self.macro_buffer))),
            ("layoutOptions", Some(js::num(self.layout_options))),
            ("tapDance", list(&self.tap_dance_entries)),
            ("combo", list(&self.combo_entries)),
            ("keyOverride", list(&self.key_override_entries)),
            ("altRepeatKey", list(&self.alt_repeat_key_entries)),
            ("qmkSettings", Some(Value::Object(self.qmk_settings_values.clone()))),
            ("macroJson", Some(Value::Array(self.macro_json(table, macro_actions_to_value)))),
            ("layerNames", Some(Value::Array(names))),
            ("viaProtocol", Some(js::num(self.via_protocol))),
            ("vialProtocol", Some(js::num(self.vial_protocol))),
            ("featureFlags", Some(js::num(self.feature_flags))),
            ("definition", self.definition.clone()),
        ]))
    }

    /// The `.vil` file of the state, which vial-gui reads.
    pub fn serialize_vial_gui(&self, table: &KeycodeTable) -> Result<String, VialGuiError> {
        let context = VilExportContext {
            rows: self.rows,
            cols: self.cols,
            layers: f64::from(self.layers),
            encoder_count: f64::from(self.encoder_count),
            vial_protocol: self.vial_protocol,
            via_protocol: self.via_protocol,
            macro_actions: self.macro_json(table, vial_gui_macro_value),
        };
        vil_to_vial_gui_json(&self.serialize(table), &context, table)
    }

    /// The `keymap.c` of the state.
    pub fn keymap_c(&self, table: &KeycodeTable) -> Result<String, KeymapExportError> {
        generate_keymap_c(&KeymapExportInput {
            layers: f64::from(self.layers),
            matrix_rows: self.rows,
            matrix_cols: self.cols,
            keymap: &self.keymap,
            encoder_layout: &self.encoder_layout,
            encoder_count: f64::from(self.encoder_count),
            serialize_keycode: &|code| table.serialize_for_c_export(code),
            custom_keycodes: js::property(self.definition.as_ref(), "customKeycodes"),
        })
    }

    /// The value of a QMK setting of a `.pipette` file.
    pub fn file_qmk_setting(&self, qsid: u16) -> Vec<u8> {
        let data = self.qmk_settings_values.get(&qsid.to_string());
        js::array(data)
            .map(|bytes| bytes.iter().map(|b| js::to_byte(js::to_number(Some(b)))).collect())
            .unwrap_or_default()
    }

    /// Sets a QMK setting of a `.pipette` file.
    pub fn set_file_qmk_setting(&mut self, qsid: u16, data: &[u8]) {
        self.qmk_settings_values.insert(qsid.to_string(), numbers(&buffer_from_bytes(data)));
    }
}
