// SPDX-License-Identifier: GPL-2.0-or-later
//! Opening a `.pipette` file as a keyboard (`loadPipetteFile` of
//! `useKeyboardLoaders.ts`).

use std::collections::HashSet;

use pipette_js_json::{Object, Value};
use pipette_keycodes::{CustomKeycode, KeyboardContext, KeycodeTable};
use pipette_layout::{KeyboardDefinition, KleError, parse_definition_layout};

use crate::favorite_transfer::table_protocol;
use crate::js;
use crate::keyboard_data::KeyboardData;
use crate::macros::{macro_actions_from_value, split_macro_buffer};
use crate::vil_file::{VilFile, derive_layer_count};
use crate::vil_macros::{VilDataError, with_stored_macros};
use crate::vil_protocol::known_protocol;

/// The layers of the table of a snapshot's `keymap.c`.
const EXPORT_LAYERS: u32 = 32;
/// More layers than any keycode table names.
const MAX_LAYERS: f64 = 1024.0;

#[derive(Debug, thiserror::Error)]
pub enum LoadFileError {
    #[error("Loading a .vil file requires a v2 file with an embedded definition")]
    NoDefinition,
    #[error(transparent)]
    Layout(#[from] KleError),
    #[error("The file has too many layers")]
    TooManyLayers,
    #[error(transparent)]
    Keycode(#[from] pipette_keycodes::UnknownKeycode),
    #[error(transparent)]
    Data(#[from] VilDataError),
}

/// A `.pipette` file as a keyboard.
#[derive(Debug)]
pub struct LoadedFile {
    /// Its `qmk_settings_values` are also what a settings reset goes back to.
    pub data: KeyboardData,
    /// The keycodes of the file's keyboard.
    pub table: KeycodeTable,
}

/// The number of macros of a file: the named ones, else those of its buffer.
pub(crate) fn macro_count_of(vil: &VilFile) -> usize {
    let macros = vil.macros();
    match vil.macro_json() {
        Some(named) => named.len(),
        None if !macros.is_empty() => split_macro_buffer(&macros, 128).len(),
        None => 16,
    }
}

/// The number of layers of a file's keymap.
pub(crate) fn layer_count_of(vil: &VilFile) -> Result<u32, LoadFileError> {
    let layers = derive_layer_count(vil.get("keymap").unwrap_or(&Value::Null));
    if layers > MAX_LAYERS {
        return Err(LoadFileError::TooManyLayers);
    }
    Ok(layers as u32)
}

/// The keycodes of the keyboard a file describes, at `vial_protocol`.
fn keyboard_table(
    vil: &VilFile,
    definition: &KeyboardDefinition,
    vial_protocol: f64,
    layers: u32,
) -> Result<KeycodeTable, LoadFileError> {
    let count = |key: &str| js::array(vil.get(key)).map_or(0, Vec::len);
    let said = vil.get("featureFlags").filter(|v| **v != Value::Null);
    let flags = js::to_int32(said.map_or(0.0, |v| js::to_number(Some(v))));
    let mut supported_features = HashSet::new();
    let mut support = |on: bool, feature: &str| {
        if on {
            supported_features.insert(feature.to_owned());
        }
    };
    support(flags & 0x01 != 0, "caps_word");
    support(flags & 0x02 != 0, "layer_lock");
    support(vial_protocol >= 5.0, "persistent_default_layer");
    support(count("altRepeatKey") > 0, "repeat_key");

    let custom_keycodes = definition.custom_keycodes().map(|custom| {
        custom
            .iter()
            .map(|c| CustomKeycode {
                name: c.name.clone(),
                title: c.title.clone(),
                short_name: c.short_name.clone(),
            })
            .collect()
    });
    Ok(KeycodeTable::for_keyboard(&KeyboardContext {
        vial_protocol: table_protocol(vial_protocol),
        layers,
        macro_count: u32::try_from(macro_count_of(vil)).unwrap_or(u32::MAX),
        tap_dance_count: u32::try_from(count("tapDance")).unwrap_or(u32::MAX),
        custom_keycodes,
        midi: definition.vial_midi().unwrap_or_default().to_owned(),
        supported_features,
    })?)
}

/// The keycodes of a snapshot's own keyboard with `layers` layers.
fn snapshot_table(
    vil: &VilFile,
    fallback_definition: Option<&Value>,
    fallback_protocol: i32,
    layers: u32,
) -> Result<KeycodeTable, LoadFileError> {
    let definition = vil.definition().or(fallback_definition).cloned().unwrap_or(Value::Null);
    let definition = KeyboardDefinition::from_value(definition);
    let protocol = known_protocol(vil).unwrap_or(fallback_protocol);
    keyboard_table(vil, &definition, f64::from(protocol), layers)
}

/// The keycodes to write a snapshot's `keymap.c` with: those of its own
/// macros, tap dances and custom keycodes, and of 32 layers, the most a
/// keyboard has, so that every layer key has its QMK name whatever the
/// snapshot's keymap holds. `fallback_definition` is for a file without one,
/// and `fallback_protocol` for a file that does not say a Vial protocol.
pub fn keymap_c_table_for_file(
    vil: &VilFile,
    fallback_definition: Option<&Value>,
    fallback_protocol: i32,
) -> Result<KeycodeTable, LoadFileError> {
    snapshot_table(vil, fallback_definition, fallback_protocol, EXPORT_LAYERS)
}

/// The keycodes to write a snapshot's `.vil` file with: as
/// [`keymap_c_table_for_file`], with the layers of the snapshot.
pub fn vial_gui_table_for_file(
    vil: &VilFile,
    fallback_definition: Option<&Value>,
    fallback_protocol: i32,
) -> Result<KeycodeTable, LoadFileError> {
    snapshot_table(vil, fallback_definition, fallback_protocol, layer_count_of(vil)?)
}

/// The dimensions of a definition: the matrix, and the highest encoder index
/// plus one.
fn geometry(definition: &KeyboardDefinition) -> Result<(f64, f64, u32), KleError> {
    let layout = parse_definition_layout(definition)?;
    Ok((definition.rows().unwrap_or_default(), definition.cols().unwrap_or_default(), layout.encoder_count))
}

impl KeyboardData {
    /// Takes the dimensions of a definition.
    pub fn apply_definition(&mut self, definition: &Value) -> Result<(), KleError> {
        let parsed = KeyboardDefinition::from_value(definition.clone());
        let (rows, cols, encoder_count) = geometry(&parsed)?;
        self.definition = Some(definition.clone());
        self.rows = rows;
        self.cols = cols;
        if parsed.keymap().is_some_and(Value::is_truthy) {
            self.encoder_count = encoder_count;
        }
        Ok(())
    }
}

/// Opens `vil` as a keyboard without a device.
pub fn load_pipette_file(vil: &VilFile) -> Result<LoadedFile, LoadFileError> {
    let definition = vil.definition().filter(|d| d.is_truthy()).ok_or(LoadFileError::NoDefinition)?;
    let parsed = KeyboardDefinition::from_value(definition.clone());
    // A file without its protocols is of the protocol 5 era.
    let protocol =
        |key: &str| vil.get(key).filter(|v| **v != Value::Null).map_or(9.0, |v| js::to_number(Some(v)));
    let vial_protocol = protocol("vialProtocol");
    let (rows, cols, encoder_count) = geometry(&parsed)?;

    let record = |key: &str| -> Result<Object, VilDataError> {
        Ok(js::entries(vil.get(key)).ok_or(VilDataError::Keycode)?.into_iter().collect())
    };
    let entries = |key: &str| js::array(vil.get(key)).cloned().ok_or(VilDataError::Entry);
    let macro_count = macro_count_of(vil);
    let layers = layer_count_of(vil)?;
    let names = vil.layer_names();
    let layer_names = (0..layers as usize)
        .map(|i| js::string(names.and_then(|n| n.get(i))).cloned().unwrap_or_else(|| "".into()))
        .collect();

    let tap_dance = entries("tapDance")?;
    let alt_repeat_key = entries("altRepeatKey")?;
    let said = vil.get("featureFlags").filter(|v| **v != Value::Null);
    let feature_flags = said.map_or(0.0, |v| js::to_number(Some(v)));
    let qmk_settings = record("qmkSettings")?;
    // Each value is copied as `[...value]` copies it.
    let copyable = |v: &Value| matches!(v, Value::Array(_) | Value::String(_));
    if !qmk_settings.iter().all(|(_, v)| copyable(v)) {
        return Err(VilDataError::Entry.into());
    }
    let supported_qsids = qmk_settings
        .keys()
        .map(|k| js::string_to_number(&k.to_string_lossy()))
        .filter(|n| !n.is_nan())
        .collect();

    let table = keyboard_table(vil, &parsed, vial_protocol, layers)?;

    // Macro names (M1, USER01, ...) need the keycodes made above.
    let stored = with_stored_macros(vil, vial_protocol, &table)?;
    let macro_buffer = stored.macros();
    let macro_buffer_size = if macro_buffer.is_empty() { 900 } else { macro_buffer.len() };
    let parsed_macros = stored
        .macro_json()
        .map(|list| list.iter().map(|m| macro_actions_from_value(m, &table).unwrap_or_default()).collect());

    let data = KeyboardData {
        is_dummy: true,
        via_protocol: protocol("viaProtocol"),
        vial_protocol,
        uid: js::string(vil.get("uid")).cloned().unwrap_or_else(|| "".into()),
        definition: Some(definition.clone()),
        layers,
        rows,
        cols,
        keymap: record("keymap")?,
        encoder_layout: record("encoderLayout")?,
        encoder_count,
        layout_options: js::to_number(vil.get("layoutOptions")),
        macro_count,
        macro_buffer_size,
        macro_buffer,
        parsed_macros,
        tap_dance_entries: tap_dance,
        combo_entries: entries("combo")?,
        key_override_entries: entries("keyOverride")?,
        alt_repeat_key_entries: alt_repeat_key,
        feature_flags,
        supported_qsids,
        qmk_settings_values: qmk_settings,
        layer_names,
        unlocked: Some(true),
    };
    Ok(LoadedFile { data, table })
}
