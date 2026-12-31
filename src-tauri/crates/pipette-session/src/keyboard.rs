// SPDX-License-Identifier: GPL-2.0-or-later
//! The keyboard on screen: what was read from a device, a `.pipette` file or
//! a definition alone, with the keycode table and layout that go with it.

use std::collections::HashSet;
use std::sync::Arc;

use pipette_js_json::{Object, Value};
use pipette_keyboard_data::KeyboardData;
use pipette_keyboard_data::entries::{
    alt_repeat_key_entry, combo_entry, key_override_entry, tap_dance_entry,
};
use pipette_keyboard_data::load_file::LoadedFile;
use pipette_keyboard_data::qmk_settings::resolve_tapping_term;
use pipette_keycodes::{CustomKeycode, KeyboardContext, KeycodeTable};
use pipette_layout::{KeyboardDefinition, KeyboardLayout, KleError, parse_definition_layout};
use pipette_typing_test::matrix::layers::KeymapLookup;
use pipette_vial::{
    AltRepeatKeyEntry, ComboEntry, ConnectionWarning, Definition, DynamicEntryCounts, Geometry,
    KeyOverrideEntry, Lighting, LoadedKeyboard, ProbeGeometry, TapDanceEntry,
};

/// Where the keyboard on screen comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// A connected keyboard.
    Device,
    /// A `.pipette` file.
    PipetteFile,
    /// A definition alone.
    Dummy,
}

/// A place of one keycode, without its layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    Key {
        row: u8,
        col: u8,
    },
    /// `direction` is 0 clockwise, 1 counterclockwise.
    Encoder {
        index: u8,
        direction: u8,
    },
}

impl Slot {
    pub(crate) fn map_key(self, layer: u8) -> String {
        match self {
            Slot::Key { row, col } => format!("{layer},{row},{col}"),
            Slot::Encoder { index, direction } => format!("{layer},{index},{direction}"),
        }
    }
}

/// What a mode and a keyboard offer (`useEditorUIState.ts`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Capabilities {
    /// Keycodes, layers, layout options and layer names.
    pub edit_keymap: bool,
    pub macros: bool,
    pub tap_dance: bool,
    pub combo: bool,
    pub key_override: bool,
    pub alt_repeat_key: bool,
    pub qmk_settings: bool,
    pub lighting: bool,
    pub matrix_tester: bool,
    pub typing_test: bool,
    pub lock: bool,
    /// Snapshots, Hub upload, JSON sideload, probing other keyboards and
    /// cloud sync.
    pub device_services: bool,
    /// `.vil`, `keymap.c` and PDF.
    pub export: bool,
}

/// Cheap to clone as `Arc<Keyboard>`.
#[derive(Clone, Debug)]
pub struct Keyboard {
    pub data: KeyboardData,
    pub table: KeycodeTable,
    pub layout: Arc<KeyboardLayout>,
    pub lighting: Lighting,
    pub dynamic_counts: DynamicEntryCounts,
    pub connection_warning: Option<ConnectionWarning>,
    /// The (row, col) positions to hold to unlock.
    pub unlock_keys: Vec<(u8, u8)>,
    /// The definition loaded by hand, shown in place of the keyboard's own.
    pub sideloaded: Option<Value>,
}

pub(crate) fn layout_of(definition: &Value) -> Result<KeyboardLayout, KleError> {
    Ok(parse_definition_layout(&KeyboardDefinition::from_value(definition.clone()))?
        .layout
        .unwrap_or_default())
}

/// The geometry [`pipette_vial::load_keyboard`] needs of a definition.
pub(crate) fn geometry(definition: &Definition) -> Result<Geometry, String> {
    let parsed = KeyboardDefinition::from_value(definition.value.clone());
    let layout = parse_definition_layout(&parsed).map_err(|e| e.to_string())?;
    let dimension = |n: Option<f64>| {
        n.filter(|n| n.fract() == 0.0 && (0.0..=255.0).contains(n))
            .map(|n| n as u32)
            .ok_or_else(|| "The definition has no usable matrix size".to_owned())
    };
    Ok(Geometry {
        rows: dimension(parsed.rows())?,
        cols: dimension(parsed.cols())?,
        encoder_count: layout.encoder_count,
    })
}

/// The geometry a probe needs of a definition.
pub(crate) fn probe_geometry(definition: &Definition) -> Result<ProbeGeometry, String> {
    let Geometry { rows, cols, .. } = geometry(definition)?;
    let parsed = KeyboardDefinition::from_value(definition.value.clone());
    let layout = layout_of(parsed.as_value()).map_err(|e| e.to_string())?;
    let encoder_indices =
        pipette_layout::encoder_indices(&layout).into_iter().filter_map(|i| u8::try_from(i).ok()).collect();
    Ok(ProbeGeometry { rows, cols, encoder_indices })
}

/// The keycodes of a keyboard just read.
fn table_of(loaded: &LoadedKeyboard) -> KeycodeTable {
    let definition = KeyboardDefinition::from_value(loaded.definition.value.clone());
    let protocol = loaded.vial_protocol.and_then(|p| i32::try_from(p).ok()).unwrap_or(-1);
    let counts = loaded.dynamic_counts;
    let mut supported_features = HashSet::new();
    if !loaded.is_dummy {
        let flags = [
            (counts.feature_flags & 0x01 != 0, "caps_word"),
            (counts.feature_flags & 0x02 != 0, "layer_lock"),
            (protocol >= 5, "persistent_default_layer"),
            (counts.alt_repeat_key > 0, "repeat_key"),
        ];
        supported_features.extend(flags.iter().filter(|(on, _)| *on).map(|(_, name)| (*name).to_owned()));
    }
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
    let context = KeyboardContext {
        vial_protocol: protocol,
        layers: u32::from(loaded.layers),
        macro_count: u32::from(loaded.macro_count),
        tap_dance_count: u32::from(counts.tap_dance),
        custom_keycodes,
        midi: definition.vial_midi().unwrap_or_default().to_owned(),
        supported_features,
    };
    KeycodeTable::for_keyboard(&context).unwrap_or_else(|err| {
        log::warn!("The keycodes of the keyboard could not be built: {err}");
        KeycodeTable::new(protocol)
    })
}

fn number(value: Option<&Value>) -> Option<i64> {
    match value {
        Some(Value::Number(n)) if n.fract() == 0.0 => Some(*n as i64),
        _ => None,
    }
}

impl Keyboard {
    /// A keyboard read from a device or made from a definition.
    pub(crate) fn from_loaded(loaded: &LoadedKeyboard) -> Result<Self, KleError> {
        let status = loaded.unlock_status.as_ref();
        let data = KeyboardData::from(loaded);
        Ok(Self {
            table: table_of(loaded),
            layout: Arc::new(layout_of(&loaded.definition.value)?),
            lighting: loaded.lighting.clone(),
            dynamic_counts: loaded.dynamic_counts,
            connection_warning: loaded.connection_warning,
            unlock_keys: status.map(|s| s.keys.clone()).unwrap_or_default(),
            sideloaded: None,
            data,
        })
    }

    pub(crate) fn from_file(file: LoadedFile) -> Result<Self, KleError> {
        let LoadedFile { data, table } = file;
        let layout = layout_of(data.definition.as_ref().unwrap_or(&Value::Null))?;
        let count = |len: usize| u8::try_from(len).unwrap_or(u8::MAX);
        let dynamic_counts = DynamicEntryCounts {
            tap_dance: count(data.tap_dance_entries.len()),
            combo: count(data.combo_entries.len()),
            key_override: count(data.key_override_entries.len()),
            alt_repeat_key: count(data.alt_repeat_key_entries.len()),
            feature_flags: data.feature_flags as u8,
        };
        Ok(Self {
            data,
            table,
            layout: Arc::new(layout),
            lighting: Lighting::default(),
            dynamic_counts,
            connection_warning: None,
            unlock_keys: Vec::new(),
            sideloaded: None,
        })
    }

    /// Takes another definition's matrix and layout (a JSON sideload).
    pub(crate) fn apply_definition(&mut self, definition: &Value) -> Result<(), KleError> {
        let layout = layout_of(definition)?;
        self.data.apply_definition(definition)?;
        self.layout = Arc::new(layout);
        self.sideloaded = Some(definition.clone());
        Ok(())
    }

    pub fn uid(&self) -> String {
        self.data.uid.to_string_lossy().into_owned()
    }

    pub fn layers(&self) -> u32 {
        self.data.layers
    }

    pub fn rows(&self) -> u32 {
        self.data.rows as u32
    }

    pub fn cols(&self) -> u32 {
        self.data.cols as u32
    }

    /// False also while the status could not be read.
    pub fn unlocked(&self) -> bool {
        self.data.unlocked == Some(true)
    }

    /// False while the unlock status could not be read: nothing may then ask
    /// for an unlock on its own.
    pub fn unlock_status_known(&self) -> bool {
        self.data.unlocked.is_some()
    }

    pub fn vial_protocol(&self) -> f64 {
        self.data.vial_protocol
    }

    fn record(&self, slot: Slot) -> &Object {
        match slot {
            Slot::Key { .. } => &self.data.keymap,
            Slot::Encoder { .. } => &self.data.encoder_layout,
        }
    }

    /// Whether the definition has this place.
    pub fn has_place(&self, layer: u8, slot: Slot) -> bool {
        u32::from(layer) < self.layers()
            && match slot {
                Slot::Key { row, col } => u32::from(row) < self.rows() && u32::from(col) < self.cols(),
                Slot::Encoder { index, direction } => {
                    let encoders = pipette_layout::encoder_indices(&self.layout);
                    direction < 2 && encoders.into_iter().any(|i| u8::try_from(i) == Ok(index))
                }
            }
    }

    /// The keycode of a place, `None` when nothing was read or written there.
    pub fn keycode_of(&self, layer: u8, slot: Slot) -> Option<i64> {
        number(self.record(slot).get(&slot.map_key(layer)))
    }

    /// The keycodes of a layer by row then column, `rows * cols` of them; a
    /// place without one is `KC_NO`.
    pub fn layer_keycodes(&self, layer: u8) -> Vec<u16> {
        let (rows, cols) = (u8::try_from(self.rows()), u8::try_from(self.cols()));
        let (rows, cols) = (rows.unwrap_or(u8::MAX), cols.unwrap_or(u8::MAX));
        let mut codes = Vec::with_capacity(usize::from(rows) * usize::from(cols));
        for row in 0..rows {
            for col in 0..cols {
                let code = self.keycode(layer, row, col).and_then(|c| u16::try_from(c).ok());
                codes.push(code.unwrap_or(0));
            }
        }
        codes
    }

    pub fn keycode(&self, layer: u8, row: u8, col: u8) -> Option<i64> {
        self.keycode_of(layer, Slot::Key { row, col })
    }

    pub fn encoder(&self, layer: u8, index: u8, direction: u8) -> Option<i64> {
        self.keycode_of(layer, Slot::Encoder { index, direction })
    }

    pub(crate) fn put_keycode(&mut self, layer: u8, slot: Slot, keycode: i64) {
        let record = match slot {
            Slot::Key { .. } => &mut self.data.keymap,
            Slot::Encoder { .. } => &mut self.data.encoder_layout,
        };
        record.insert(slot.map_key(layer), Value::Number(keycode as f64));
    }

    pub fn tap_dance(&self, index: usize) -> Option<TapDanceEntry> {
        tap_dance_entry(self.data.tap_dance_entries.get(index)?, &self.table).ok().flatten()
    }

    pub fn combo(&self, index: usize) -> Option<ComboEntry> {
        combo_entry(self.data.combo_entries.get(index)?, &self.table).ok().flatten()
    }

    pub fn key_override(&self, index: usize) -> Option<KeyOverrideEntry> {
        key_override_entry(self.data.key_override_entries.get(index)?, &self.table).ok().flatten()
    }

    pub fn alt_repeat_key(&self, index: usize) -> Option<AltRepeatKeyEntry> {
        alt_repeat_key_entry(self.data.alt_repeat_key_entries.get(index)?, &self.table).ok().flatten()
    }

    pub fn layer_names(&self) -> Vec<String> {
        self.data.layer_names.iter().map(|n| n.to_string_lossy().into_owned()).collect()
    }

    pub fn tapping_term_ms(&self) -> f64 {
        f64::from(resolve_tapping_term(Some(&self.data.qmk_settings_values)).term_ms)
    }

    pub fn capabilities(&self, mode: Mode) -> Capabilities {
        let device = mode == Mode::Device;
        let content = mode != Mode::Dummy;
        let definition = self.data.definition.as_ref().and_then(Value::as_object);
        let lighting = definition.and_then(|d| d.get("lighting")).and_then(Value::as_str);
        let counts = self.dynamic_counts;
        Capabilities {
            edit_keymap: content,
            macros: content && self.data.macro_count > 0,
            tap_dance: content && counts.tap_dance > 0,
            combo: content && counts.combo > 0,
            key_override: content && counts.key_override > 0,
            alt_repeat_key: content && counts.alt_repeat_key > 0,
            qmk_settings: content && !self.data.supported_qsids.is_empty(),
            lighting: device
                && matches!(
                    lighting,
                    Some("qmk_backlight" | "qmk_rgblight" | "qmk_backlight_rgblight" | "vialrgb")
                ),
            matrix_tester: device && self.data.vial_protocol >= 3.0,
            typing_test: content,
            lock: device,
            device_services: device,
            export: content,
        }
    }
}

impl KeymapLookup for Keyboard {
    fn keycode_at(&self, layer: u32, row: u32, col: u32) -> Option<u16> {
        let code =
            self.keycode(u8::try_from(layer).ok()?, u8::try_from(row).ok()?, u8::try_from(col).ok()?)?;
        u16::try_from(code).ok()
    }
}
