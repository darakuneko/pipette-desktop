// SPDX-License-Identifier: GPL-2.0-or-later
//! `keymap.c` and the `.vil` file made of a saved snapshot, without loading
//! it (`handleExportEntryKeymapC` and `handleExportEntryVil` of the layout
//! store).

use pipette_js_json::Value;
use pipette_keycodes::KeycodeTable;
use pipette_layout::{KeyboardDefinition, KleError, parse_definition_layout};

use crate::js;
use crate::keymap_export::{KeymapExportError, KeymapExportInput, generate_keymap_c};
use crate::load_file::{LoadFileError, layer_count_of, macro_count_of};
use crate::macros::{deserialize_macro, macro_actions_to_value, split_macro_buffer};
use crate::vil_compat::{VialGuiError, VilExportContext, vil_to_vial_gui_json};
use crate::vil_file::VilFile;
use crate::vil_macros::with_stored_macros;
use crate::vil_protocol::{known_protocol, table_for_file};

#[derive(Debug, thiserror::Error)]
pub enum FileExportError {
    #[error(transparent)]
    Layout(#[from] KleError),
    #[error(transparent)]
    File(#[from] LoadFileError),
    #[error(transparent)]
    KeymapC(#[from] KeymapExportError),
    #[error(transparent)]
    VialGui(#[from] VialGuiError),
}

/// The protocols of the keyboard on screen, for a snapshot that does not say
/// its own.
#[derive(Clone, Copy, Debug)]
pub struct ConnectedProtocols {
    pub vial_protocol: f64,
    pub via_protocol: f64,
}

/// The matrix, encoders and custom keycodes of a snapshot's definition, or of
/// the fallback one when it has none.
struct Shape {
    rows: f64,
    cols: f64,
    encoder_count: u32,
    custom_keycodes: Option<Value>,
}

fn shape_of(vil: &VilFile, fallback_definition: Option<&Value>) -> Result<Shape, KleError> {
    let definition = vil.definition().or(fallback_definition);
    let Some(definition) = definition else {
        return Ok(Shape { rows: 0.0, cols: 0.0, encoder_count: 0, custom_keycodes: None });
    };
    let parsed = KeyboardDefinition::from_value(definition.clone());
    let layout = parse_definition_layout(&parsed)?;
    Ok(Shape {
        rows: parsed.rows().unwrap_or_default(),
        cols: parsed.cols().unwrap_or_default(),
        encoder_count: layout.encoder_count,
        custom_keycodes: js::property(Some(definition), "customKeycodes").cloned(),
    })
}

fn record(vil: &VilFile, key: &str) -> pipette_js_json::Object {
    js::entries(vil.get(key)).unwrap_or_default().into_iter().collect()
}

/// The `keymap.c` of a snapshot. `table` is
/// [`crate::load_file::keymap_c_table_for_file`]'s.
pub fn keymap_c_of_file(
    vil: &VilFile,
    fallback_definition: Option<&Value>,
    table: &KeycodeTable,
) -> Result<String, FileExportError> {
    let shape = shape_of(vil, fallback_definition)?;
    let table = table_for_file(vil, table);
    Ok(generate_keymap_c(&KeymapExportInput {
        layers: f64::from(layer_count_of(vil)?),
        matrix_rows: shape.rows,
        matrix_cols: shape.cols,
        keymap: &record(vil, "keymap"),
        encoder_layout: &record(vil, "encoderLayout"),
        encoder_count: f64::from(shape.encoder_count),
        serialize_keycode: &|code| table.serialize_for_c_export(code),
        custom_keycodes: shape.custom_keycodes.as_ref(),
    })?)
}

/// The `.vil` file of a snapshot, with as many macros as the snapshot has.
/// `table` is [`crate::load_file::vial_gui_table_for_file`]'s.
pub fn vial_gui_of_file(
    vil: &VilFile,
    fallback_definition: Option<&Value>,
    connected: ConnectedProtocols,
    table: &KeycodeTable,
) -> Result<String, FileExportError> {
    let shape = shape_of(vil, fallback_definition)?;
    let table = table_for_file(vil, table);
    let (vial_protocol, via_protocol) = match known_protocol(vil) {
        Some(protocol) => {
            let said = vil.get("viaProtocol").filter(|v| **v != Value::Null);
            let via = said.map_or(connected.via_protocol, |v| js::to_number(Some(v)));
            (f64::from(protocol), via)
        }
        None => (connected.vial_protocol, connected.via_protocol),
    };
    let stored = with_stored_macros(vil, vial_protocol, &table).map_err(VialGuiError::Data)?;
    let count = macro_count_of(vil);
    let split = split_macro_buffer(&stored.macros(), count);
    let macro_actions = (0..count)
        .map(|i| split.get(i).map(Vec::as_slice).unwrap_or_default())
        .map(|m| macro_actions_to_value(&deserialize_macro(m, vial_protocol), &table))
        .collect();
    let context = VilExportContext {
        rows: shape.rows,
        cols: shape.cols,
        layers: f64::from(layer_count_of(vil)?),
        encoder_count: f64::from(shape.encoder_count),
        vial_protocol,
        via_protocol,
        macro_actions,
    };
    Ok(vil_to_vial_gui_json(vil, &context, &table)?)
}
