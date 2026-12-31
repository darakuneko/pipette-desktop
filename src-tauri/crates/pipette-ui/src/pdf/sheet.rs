// SPDX-License-Identifier: GPL-2.0-or-later
//! What the keymap export is drawn from: an open keyboard, or a saved layout
//! with the keyboard its file describes.

use pipette_js_json::{Object, Value};
use pipette_keyboard_data::load_file::{LoadFileError, keymap_c_table_for_file};
use pipette_keyboard_data::macros::{deserialize_all_macros, deserialize_macro, split_macro_buffer};
use pipette_keyboard_data::vil_file::{VilFile, derive_layer_count};
use pipette_keyboard_data::vil_macros::with_stored_macros;
use pipette_keyboard_data::vil_protocol::known_protocol;
use pipette_keyboard_data::{KeyboardData, MacroAction};
use pipette_keycodes::KeycodeTable;
use pipette_layout::{
    KeyboardDefinition, KleError, KleKey, LayoutOptionValues, decode_layout_options, parse_definition_layout,
};

/// The most macros read from a saved file's buffer.
const FILE_MACROS: usize = 128;
/// The most layers a keyboard has.
const MAX_LAYERS: f64 = 32.;

/// Why a saved layout cannot be drawn.
#[derive(Debug, thiserror::Error)]
pub enum SheetError {
    #[error(transparent)]
    Layout(#[from] KleError),
    #[error(transparent)]
    File(#[from] LoadFileError),
    #[error("The macros of the file cannot be read")]
    Macros,
}

/// A keymap with what names its keycodes.
pub struct KeymapSheet {
    pub device_name: String,
    pub layers: u32,
    /// Every key of the definition.
    pub keys: Vec<KleKey>,
    pub options: LayoutOptionValues,
    pub table: KeycodeTable,
    /// `"layer,row,col"` to keycode.
    pub keymap: Object,
    /// `"layer,index,direction"` to keycode.
    pub encoders: Object,
    pub tap_dance: Vec<Value>,
    pub combo: Vec<Value>,
    pub key_override: Vec<Value>,
    pub alt_repeat_key: Vec<Value>,
    pub macros: Vec<Vec<MacroAction>>,
}

fn code(map: &Object, position: &str) -> i64 {
    match map.get(position) {
        Some(Value::Number(n)) => *n as i64,
        _ => 0,
    }
}

/// The options `packed` chooses of a definition's labels; none when it is
/// negative or the definition has no labels.
fn options(definition: &KeyboardDefinition, packed: f64) -> LayoutOptionValues {
    match definition.layout_labels() {
        Some(labels) => decode_layout_options(packed as i64, labels),
        None => LayoutOptionValues::new(),
    }
}

impl KeymapSheet {
    pub(super) fn key_code(&self, layer: u32, key: &KleKey) -> i64 {
        key.matrix_pos().map_or(0, |at| code(&self.keymap, &format!("{layer},{},{}", at.row, at.col)))
    }

    pub(super) fn encoder_code(&self, layer: u32, key: &KleKey) -> i64 {
        key.encoder_pos()
            .map_or(0, |at| code(&self.encoders, &format!("{layer},{},{}", at.index, at.direction)))
    }

    /// The keymap of an open keyboard, whose definition's keys are `keys`
    /// and whose keycodes `table` names.
    pub fn of_keyboard(
        data: &KeyboardData,
        keys: &[KleKey],
        table: &KeycodeTable,
        device_name: &str,
    ) -> Self {
        let definition = data.definition.clone().map(KeyboardDefinition::from_value);
        let macros = data.parsed_macros.clone().unwrap_or_else(|| {
            deserialize_all_macros(&data.macro_buffer, data.vial_protocol, data.macro_count)
        });
        Self {
            device_name: device_name.to_owned(),
            layers: data.layers,
            keys: keys.to_vec(),
            options: definition.map_or_else(LayoutOptionValues::new, |d| options(&d, data.layout_options)),
            table: table.clone(),
            keymap: data.keymap.clone(),
            encoders: data.encoder_layout.clone(),
            tap_dance: data.tap_dance_entries.clone(),
            combo: data.combo_entries.clone(),
            key_override: data.key_override_entries.clone(),
            alt_repeat_key: data.alt_repeat_key_entries.clone(),
            macros,
        }
    }

    /// The keymap of the saved layout `vil`. `fallback_definition` is for a
    /// file without one, and `fallback_protocol` for a file that does not say
    /// a Vial protocol.
    pub fn of_file(
        vil: &VilFile,
        fallback_definition: Option<&Value>,
        fallback_protocol: i32,
        device_name: &str,
    ) -> Result<Self, SheetError> {
        let table = keymap_c_table_for_file(vil, fallback_definition, fallback_protocol)?;
        let definition = vil.definition().or(fallback_definition).cloned();
        let definition = KeyboardDefinition::from_value(definition.unwrap_or(Value::Null));
        let layout = parse_definition_layout(&definition)?.layout.unwrap_or_default();
        let protocol = f64::from(known_protocol(vil).unwrap_or(fallback_protocol));
        let stored = with_stored_macros(vil, protocol, &table).map_err(|_| SheetError::Macros)?;
        let macros = split_macro_buffer(&stored.macros(), FILE_MACROS)
            .iter()
            .map(|bytes| deserialize_macro(bytes, protocol))
            .collect();
        let layers = derive_layer_count(vil.get("keymap").unwrap_or(&Value::Null)).min(MAX_LAYERS);
        let record = |key: &str| vil.get(key).and_then(Value::as_object).cloned().unwrap_or_default();
        let list = |key: &str| match vil.get(key) {
            Some(Value::Array(entries)) => entries.clone(),
            _ => Vec::new(),
        };
        let packed = match vil.get("layoutOptions") {
            Some(Value::Number(n)) => *n,
            _ => -1.,
        };
        Ok(Self {
            device_name: device_name.to_owned(),
            layers: layers as u32,
            keys: layout.keys,
            options: options(&definition, packed),
            table,
            keymap: record("keymap"),
            encoders: record("encoderLayout"),
            tap_dance: list("tapDance"),
            combo: list("combo"),
            key_override: list("keyOverride"),
            alt_repeat_key: list("altRepeatKey"),
            macros,
        })
    }
}
