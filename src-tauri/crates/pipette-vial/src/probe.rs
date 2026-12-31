// SPDX-License-Identifier: GPL-2.0-or-later
//! Reading another keyboard's definition, keymap, layout options and encoders
//! for the layout picker (`src/shared/hid/probe-sequence.ts`), normally over a
//! [`crate::ProbeHandle`]. No request is sent again.

use std::collections::{BTreeMap, HashSet};

use pipette_hid::HidError;
use pipette_js_json::Value;

use crate::definition::{Definition, DefinitionError};
use crate::error::ProtocolError;
use crate::keymap::{keymap_bytes, read_keymap};
use crate::protocol::Protocol;
use crate::transport::Transport;

/// The dimensions of a definition: the matrix, and the distinct encoder
/// indices of the layout in the order they first appear.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProbeGeometry {
    pub rows: u32,
    pub cols: u32,
    pub encoder_indices: Vec<u8>,
}

/// Parses the layout of a definition; an error fails the probe.
pub type ProbeGeometryFn<'a> = &'a dyn Fn(&Definition) -> Result<ProbeGeometry, String>;

#[derive(Clone, Debug, PartialEq)]
pub struct ProbeResult {
    /// `0x` and 16 lowercase hex digits.
    pub uid: String,
    /// The definition's `name`, `Unknown` without one.
    pub name: String,
    /// Read as a signed number, unlike [`crate::KeyboardId`].
    pub vial_protocol: i32,
    pub definition: Definition,
    pub layers: u8,
    pub rows: u32,
    pub cols: u32,
    /// Layer-major then row-major, `layers * rows * cols` keycodes.
    pub keymap: Vec<u16>,
    /// (layer, encoder index) to the clockwise and counterclockwise keycodes.
    pub encoders: BTreeMap<(u8, u8), [u16; 2]>,
    /// The number of distinct encoder indices.
    pub encoder_count: u32,
    /// Read as a signed number.
    pub layout_options: i32,
}

#[derive(Debug, thiserror::Error)]
pub enum ProbeError {
    #[error(transparent)]
    Protocol(#[from] ProtocolError),
    #[error(transparent)]
    Definition(#[from] DefinitionError),
    #[error("{0}")]
    Geometry(String),
    #[error("The definition declares a keyboard too large to read")]
    TooLarge,
}

impl From<HidError> for ProbeError {
    fn from(err: HidError) -> Self {
        Self::Protocol(err.into())
    }
}

pub fn run_probe_sequence<T: Transport>(
    transport: T,
    geometry: ProbeGeometryFn<'_>,
) -> Result<ProbeResult, ProbeError> {
    let protocol = Protocol::new(transport);

    let id = protocol.get_keyboard_id()?;

    let definition = protocol.get_definition()?;
    let name = match definition.member("name") {
        None | Some(Value::Null) => "Unknown".to_owned(),
        Some(Value::String(name)) => name.to_string_lossy().into_owned(),
        Some(other) => pipette_js_json::stringify(other),
    };
    let ProbeGeometry { rows, cols, mut encoder_indices } =
        geometry(&definition).map_err(ProbeError::Geometry)?;
    let mut seen = HashSet::new();
    encoder_indices.retain(|&index| seen.insert(index));

    let layers = protocol.get_layer_count()?;

    let total = keymap_bytes(layers, rows, cols).ok_or(ProbeError::TooLarge)?;
    let keymap = read_keymap(&protocol, total)?;

    let layout_options = protocol.get_layout_options()? as i32;

    let mut encoders = BTreeMap::new();
    for &index in &encoder_indices {
        for layer in 0..layers {
            encoders.insert((layer, index), protocol.get_encoder(layer, index)?);
        }
    }

    Ok(ProbeResult {
        uid: id.uid,
        name,
        vial_protocol: id.vial_protocol as i32,
        definition,
        layers,
        rows,
        cols,
        keymap,
        encoders,
        encoder_count: encoder_indices.len() as u32,
        layout_options,
    })
}
