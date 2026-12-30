// SPDX-License-Identifier: GPL-2.0-or-later
//! The keyboard definition a Vial keyboard stores, and the layout in it.

use indexmap::IndexSet;
use pipette_js_json::{ParseError, Value, js_string};

use crate::layout_options::LayoutLabel;
use crate::parser::{KleError, parse_kle};
use crate::types::{KeyboardLayout, KleKey};

/// A user keycode of the definition.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CustomKeycode {
    pub name: Option<String>,
    pub title: Option<String>,
    pub short_name: Option<String>,
}

/// A keyboard definition. Every member is optional: a missing or unusable
/// one reads as `None` and never fails the whole definition. The parsed JSON
/// is kept, so writing it back keeps the members this type does not name, in
/// their original order.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyboardDefinition {
    source: Value,
    name: Option<String>,
    rows: Option<f64>,
    cols: Option<f64>,
    layout_labels: Option<Vec<LayoutLabel>>,
    lighting: Option<String>,
    custom_keycodes: Option<Vec<CustomKeycode>>,
    midi: Option<String>,
    layer_count: Option<f64>,
}

fn member<'a>(value: Option<&'a Value>, key: &str) -> Option<&'a Value> {
    value.and_then(Value::as_object).and_then(|object| object.get(key))
}

/// The text of a member that is neither missing nor null.
fn text(value: Option<&Value>) -> Option<String> {
    value.filter(|v| **v != Value::Null).map(|v| js_string(Some(v)))
}

/// The text of a member that is a string.
fn string(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::String(s)) => Some(s.to_string_lossy().into_owned()),
        _ => None,
    }
}

fn number(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::Number(n)) => Some(*n),
        _ => None,
    }
}

fn array(value: Option<&Value>) -> Option<&[Value]> {
    match value {
        Some(Value::Array(items)) => Some(items),
        _ => None,
    }
}

impl KeyboardDefinition {
    /// Reads the definition's JSON text.
    pub fn from_json(json: &str) -> Result<Self, ParseError> {
        pipette_js_json::parse(json).map(Self::from_value)
    }

    /// Reads an already parsed definition.
    pub fn from_value(source: Value) -> Self {
        let root = Some(&source);
        let matrix = member(root, "matrix");
        let custom_keycodes = array(member(root, "customKeycodes")).map(|items| {
            items
                .iter()
                .map(|item| CustomKeycode {
                    name: text(member(Some(item), "name")),
                    title: text(member(Some(item), "title")),
                    short_name: text(member(Some(item), "shortName")),
                })
                .collect()
        });
        Self {
            name: text(member(root, "name")),
            rows: number(member(matrix, "rows")),
            cols: number(member(matrix, "cols")),
            layout_labels: array(member(member(root, "layouts"), "labels"))
                .map(|labels| labels.iter().map(LayoutLabel::from_value).collect()),
            lighting: string(member(root, "lighting")),
            custom_keycodes,
            midi: string(member(member(root, "vial"), "midi")),
            layer_count: number(member(member(root, "dynamic_keymap"), "layer_count")),
            source,
        }
    }

    /// The whole definition as it was read.
    pub fn as_value(&self) -> &Value {
        &self.source
    }

    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Matrix row count.
    pub fn rows(&self) -> Option<f64> {
        self.rows
    }

    /// Matrix column count.
    pub fn cols(&self) -> Option<f64> {
        self.cols
    }

    pub fn layout_labels(&self) -> Option<&[LayoutLabel]> {
        self.layout_labels.as_deref()
    }

    /// The KLE data, `layouts.keymap`.
    pub fn keymap(&self) -> Option<&Value> {
        member(member(Some(&self.source), "layouts"), "keymap")
    }

    pub fn lighting(&self) -> Option<&str> {
        self.lighting.as_deref()
    }

    pub fn custom_keycodes(&self) -> Option<&[CustomKeycode]> {
        self.custom_keycodes.as_deref()
    }

    /// `vial.midi`.
    pub fn vial_midi(&self) -> Option<&str> {
        self.midi.as_deref()
    }

    /// `dynamic_keymap.layer_count`, not checked for range.
    pub fn layer_count(&self) -> Option<f64> {
        self.layer_count
    }
}

/// The layout of a definition and the encoders in it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DefinitionLayout {
    /// `None` when the definition has no keymap.
    pub layout: Option<KeyboardLayout>,
    /// Highest encoder index + 1, as vial-gui counts.
    pub encoder_count: u32,
    /// The encoder indices present, in order of appearance.
    pub encoder_idx: IndexSet<u32>,
}

/// The distinct encoder indices of a layout, in order of appearance.
pub fn encoder_indices(layout: &KeyboardLayout) -> IndexSet<u32> {
    layout.keys.iter().filter_map(KleKey::encoder_pos).map(|pos| pos.index).collect()
}

/// Parses the definition's KLE layout and collects its encoders.
pub fn parse_definition_layout(definition: &KeyboardDefinition) -> Result<DefinitionLayout, KleError> {
    let Some(keymap) = definition.keymap().filter(|keymap| keymap.is_truthy()) else {
        return Ok(DefinitionLayout::default());
    };
    let rows: &[Value] = match keymap {
        Value::Array(rows) => rows,
        // A string has no array rows in it.
        Value::String(_) => &[],
        _ => return Err(KleError::RowsNotIterable),
    };
    let layout = parse_kle(rows)?;
    let encoder_idx = encoder_indices(&layout);
    let encoder_count = encoder_idx.iter().max().map_or(0, |max| max.saturating_add(1));
    Ok(DefinitionLayout { layout: Some(layout), encoder_count, encoder_idx })
}
