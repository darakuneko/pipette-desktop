// SPDX-License-Identifier: GPL-2.0-or-later
//! The order and rules of reading a keyboard
//! (`src/renderer/hooks/useKeyboardReload.ts`), and the blank keyboard built
//! from a definition alone (`loadDummy` of `useKeyboardLoaders.ts`).
//!
//! Only the wire is read here. Saved settings, keycode names and
//! keyboard-specific keycodes are up to the caller, which finds what it needs
//! for them in [`LoadedKeyboard`].

use std::collections::{BTreeMap, HashSet};

use pipette_js_json::Value;

use crate::constants::{
    QMK_BACKLIGHT_BRIGHTNESS, QMK_BACKLIGHT_EFFECT, QMK_RGBLIGHT_BRIGHTNESS, QMK_RGBLIGHT_COLOR,
    QMK_RGBLIGHT_EFFECT, QMK_RGBLIGHT_EFFECT_SPEED, VIAL_PROTOCOL_DYNAMIC, VIAL_PROTOCOL_QMK_SETTINGS,
};
use crate::definition::{Definition, DefinitionError};
use crate::error::ProtocolError;
use crate::keymap::{keymap_bytes, read_keymap};
use crate::loaded::{ConnectionWarning, LoadedKeyboard};
use crate::protocol::Protocol;
use crate::qmk_settings::normalize_qmk_setting_data;
use crate::transport::Transport;
use crate::types::{KeyboardId, UnlockStatus};

/// Encoder indices are one byte on the wire.
const MAX_ENCODERS: u32 = 256;

const DUMMY_DEFAULT_LAYERS: u8 = 4;
const DUMMY_MAX_LAYERS: u8 = 32;
const DUMMY_MACRO_COUNT: u8 = 16;
const DUMMY_MACRO_BUFFER_SIZE: u16 = 900;

/// The dimensions of a definition: the matrix, and the highest encoder index
/// of the layout plus one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Geometry {
    pub rows: u32,
    pub cols: u32,
    pub encoder_count: u32,
}

/// Parses the layout of a definition; an error fails the load.
pub type GeometryFn<'a> = &'a dyn Fn(&Definition) -> Result<Geometry, String>;

/// The stage being read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadPhase {
    Protocol,
    Definition,
    Keymap,
    Macros,
    DynamicEntries,
    Settings,
}

impl LoadPhase {
    /// The translation key.
    pub fn key(self) -> &'static str {
        match self {
            Self::Protocol => "loading.protocol",
            Self::Definition => "loading.definition",
            Self::Keymap => "loading.keymap",
            Self::Macros => "loading.macros",
            Self::DynamicEntries => "loading.dynamicEntries",
            Self::Settings => "loading.settings",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadEvent<'a> {
    Phase(LoadPhase),
    /// Sent as soon as the keyboard has identified itself, before the rest is
    /// read, so work keyed by the UID can start alongside.
    Uid(&'a str),
}

/// How a failed load is reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadFailure {
    /// The keyboard did not prove that it speaks Vial: identification or the
    /// definition failed. A VIA keyboard can echo the identification and
    /// only fail at the definition.
    NotVial,
    LoadFailed,
}

#[derive(Debug, thiserror::Error)]
pub enum LoadCause {
    #[error(transparent)]
    Protocol(#[from] ProtocolError),
    #[error(transparent)]
    Definition(#[from] DefinitionError),
    #[error("{0}")]
    Geometry(String),
    #[error("The definition declares a keyboard too large to read")]
    TooLarge,
}

#[derive(Debug, thiserror::Error)]
#[error("Keyboard load failed during {}: {cause}", .phase.key())]
pub struct LoadError {
    pub reason: LoadFailure,
    pub phase: LoadPhase,
    pub cause: LoadCause,
}

/// Reads the whole keyboard. A failure after the definition is `LoadFailed`,
/// except the parts that only raise a connection warning.
pub fn load_keyboard<T: Transport>(
    protocol: &Protocol<T>,
    geometry: GeometryFn<'_>,
    on_event: &mut dyn FnMut(LoadEvent<'_>),
) -> Result<LoadedKeyboard, LoadError> {
    let mut phase = LoadPhase::Protocol;
    on_event(LoadEvent::Phase(phase));
    let not_vial = |phase, cause| LoadError { reason: LoadFailure::NotVial, phase, cause };

    let (via_protocol, id) = identify(protocol).map_err(|err| not_vial(phase, err.into()))?;
    on_event(LoadEvent::Uid(&id.uid));

    let mut enter = |next: LoadPhase, current: &mut LoadPhase| {
        *current = next;
        on_event(LoadEvent::Phase(next));
    };
    let failed = |phase, cause| LoadError { reason: LoadFailure::LoadFailed, phase, cause };

    enter(LoadPhase::Definition, &mut phase);
    let metadata = read_metadata(protocol).map_err(|err| failed(phase, err.into()))?;
    let definition = protocol.get_definition().map_err(|err| not_vial(phase, err.into()))?;

    let mut keyboard = LoadedKeyboard::empty(definition);
    keyboard.via_protocol = Some(via_protocol);
    keyboard.vial_protocol = Some(id.vial_protocol);
    keyboard.uid = id.uid;
    (keyboard.layers, keyboard.macro_count, keyboard.macro_buffer_size) = metadata;

    let result = read_contents(protocol, geometry, &mut keyboard, &mut |next| enter(next, &mut phase));
    match result {
        Ok(()) => Ok(keyboard),
        Err(cause) => Err(failed(phase, cause)),
    }
}

fn identify<T: Transport>(protocol: &Protocol<T>) -> Result<(u16, KeyboardId), ProtocolError> {
    Ok((protocol.get_protocol_version()?, protocol.get_keyboard_id()?))
}

/// Layer count, macro count and macro buffer size.
fn read_metadata<T: Transport>(protocol: &Protocol<T>) -> Result<(u8, u8, u16), ProtocolError> {
    Ok((protocol.get_layer_count()?, protocol.get_macro_count()?, protocol.get_macro_buffer_size()?))
}

/// Everything after the definition.
fn read_contents<T: Transport>(
    protocol: &Protocol<T>,
    geometry: GeometryFn<'_>,
    keyboard: &mut LoadedKeyboard,
    enter: &mut dyn FnMut(LoadPhase),
) -> Result<(), LoadCause> {
    apply_geometry(geometry, keyboard)?;
    if read_lighting(protocol, keyboard).is_err() {
        warn_partial(keyboard);
    }

    enter(LoadPhase::Keymap);
    keyboard.layout_options = protocol.get_layout_options()?;
    let total = keymap_bytes(keyboard.layers, keyboard.rows, keyboard.cols).ok_or(LoadCause::TooLarge)?;
    keyboard.keymap = read_keymap(protocol, total)?;
    read_encoders(protocol, keyboard)?;

    let vial_protocol = keyboard.vial_protocol.unwrap_or_default();
    let dynamic = vial_protocol >= VIAL_PROTOCOL_DYNAMIC;
    if dynamic {
        match protocol.get_dynamic_entry_count() {
            Ok(counts) => keyboard.dynamic_counts = counts,
            Err(ProtocolError::EchoDetected) => {
                keyboard.connection_warning = Some(ConnectionWarning::EchoDetected);
            }
            Err(err) => return Err(err.into()),
        }
    }

    enter(LoadPhase::Macros);
    if keyboard.macro_buffer_size > 0 {
        keyboard.macro_buffer = protocol.get_macro_buffer(keyboard.macro_buffer_size)?;
    }

    enter(LoadPhase::DynamicEntries);
    if dynamic {
        read_dynamic_entries(protocol, keyboard)?;
    }

    enter(LoadPhase::Settings);
    if vial_protocol >= VIAL_PROTOCOL_QMK_SETTINGS {
        read_qmk_settings(protocol, keyboard);
    }
    match protocol.get_unlock_status() {
        Ok(status) => keyboard.unlock_status = Some(status),
        Err(_) => warn_partial(keyboard),
    }
    Ok(())
}

/// Never replaces an echo warning.
fn warn_partial(keyboard: &mut LoadedKeyboard) {
    keyboard.connection_warning.get_or_insert(ConnectionWarning::PartialLoad);
}

fn apply_geometry(geometry: GeometryFn<'_>, keyboard: &mut LoadedKeyboard) -> Result<(), LoadCause> {
    let Geometry { rows, cols, encoder_count } =
        geometry(&keyboard.definition).map_err(LoadCause::Geometry)?;
    keyboard.rows = rows;
    keyboard.cols = cols;
    keyboard.encoder_count = encoder_count;
    Ok(())
}

/// Each value is kept as it arrives, so a failure leaves the earlier ones.
fn read_lighting<T: Transport>(
    protocol: &Protocol<T>,
    keyboard: &mut LoadedKeyboard,
) -> Result<(), ProtocolError> {
    let kind = keyboard.definition.member("lighting").and_then(Value::as_str).unwrap_or_default();
    let backlight = matches!(kind, "qmk_backlight" | "qmk_backlight_rgblight");
    let rgblight = matches!(kind, "qmk_rgblight" | "qmk_backlight_rgblight");
    let vialrgb = kind == "vialrgb";
    let lighting = &mut keyboard.lighting;
    let value = |id| protocol.get_lighting_value(id).map(|v| v[0]);

    if vialrgb {
        let info = protocol.get_vialrgb_info()?;
        lighting.vialrgb_version = Some(info.version);
        lighting.vialrgb_max_brightness = info.max_brightness;
        if info.version == 1 {
            lighting.vialrgb_supported = protocol.get_vialrgb_supported()?;
            let mode = protocol.get_vialrgb_mode()?;
            lighting.vialrgb_mode = mode.mode;
            lighting.vialrgb_speed = mode.speed;
            lighting.vialrgb_hue = mode.hue;
            lighting.vialrgb_sat = mode.sat;
            lighting.vialrgb_val = mode.val.min(info.max_brightness);
        }
    }
    if backlight {
        lighting.backlight_brightness = value(QMK_BACKLIGHT_BRIGHTNESS)?;
        lighting.backlight_effect = value(QMK_BACKLIGHT_EFFECT)?;
    }
    if rgblight {
        lighting.rgblight_brightness = value(QMK_RGBLIGHT_BRIGHTNESS)?;
        lighting.rgblight_effect = value(QMK_RGBLIGHT_EFFECT)?;
        lighting.rgblight_effect_speed = value(QMK_RGBLIGHT_EFFECT_SPEED)?;
        let color = protocol.get_lighting_value(QMK_RGBLIGHT_COLOR)?;
        lighting.rgblight_hue = color[0];
        lighting.rgblight_sat = color[1];
    }
    Ok(())
}

fn read_encoders<T: Transport>(
    protocol: &Protocol<T>,
    keyboard: &mut LoadedKeyboard,
) -> Result<(), LoadCause> {
    if keyboard.encoder_count > MAX_ENCODERS {
        return Err(LoadCause::TooLarge);
    }
    for layer in 0..keyboard.layers {
        for index in 0..keyboard.encoder_count {
            keyboard.encoders.push(protocol.get_encoder(layer, index as u8)?);
        }
    }
    Ok(())
}

fn read_dynamic_entries<T: Transport>(
    protocol: &Protocol<T>,
    keyboard: &mut LoadedKeyboard,
) -> Result<(), ProtocolError> {
    let counts = keyboard.dynamic_counts;
    for i in 0..counts.tap_dance {
        keyboard.tap_dance_entries.push(protocol.get_tap_dance(i)?);
    }
    for i in 0..counts.combo {
        keyboard.combo_entries.push(protocol.get_combo(i)?);
    }
    for i in 0..counts.key_override {
        keyboard.key_override_entries.push(protocol.get_key_override(i)?);
    }
    for i in 0..counts.alt_repeat_key {
        keyboard.alt_repeat_key_entries.push(protocol.get_alt_repeat_key(i)?);
    }
    Ok(())
}

/// The list of supported QSIDs, then the value of each. Failures only warn.
fn read_qmk_settings<T: Transport>(protocol: &Protocol<T>, keyboard: &mut LoadedKeyboard) {
    match query_qsids(protocol) {
        Ok(qsids) => keyboard.supported_qsids = qsids,
        Err(ProtocolError::EchoDetected) => {
            keyboard.connection_warning = Some(ConnectionWarning::EchoDetected);
        }
        Err(_) => warn_partial(keyboard),
    }
    // All values or none: a saved copy of the settings is filled from these
    // only while it has none, so a partial set would leave the rest out of it
    // for good.
    let values: Result<BTreeMap<_, _>, ProtocolError> = keyboard
        .supported_qsids
        .iter()
        .map(|&qsid| Ok((qsid, normalize_qmk_setting_data(qsid, &protocol.qmk_settings_get(qsid)?))))
        .collect();
    match values {
        Ok(values) => keyboard.qmk_settings_values = values,
        Err(_) => warn_partial(keyboard),
    }
}

fn query_qsids<T: Transport>(protocol: &Protocol<T>) -> Result<Vec<u16>, ProtocolError> {
    let mut supported = Vec::new();
    let mut seen = HashSet::new();
    let mut cursor: u16 = 0;
    while cursor != 0xffff {
        let page = protocol.qmk_settings_query(cursor)?;
        let previous = cursor;
        for pair in page.chunks_exact(2) {
            let qsid = u16::from_le_bytes([pair[0], pair[1]]);
            cursor = cursor.max(qsid);
            if qsid != 0xffff && seen.insert(qsid) {
                supported.push(qsid);
            }
        }
        if cursor == previous {
            break;
        }
    }
    Ok(supported)
}

/// A keyboard with nothing assigned, from its definition alone: unlocked, all
/// keycodes KC_NO, `dynamic_keymap.layer_count` layers (4 when absent or not
/// an integer from 1 to 32).
pub fn load_dummy(definition: Definition, geometry: GeometryFn<'_>) -> Result<LoadedKeyboard, LoadCause> {
    let layer_count = definition
        .member("dynamic_keymap")
        .and_then(Value::as_object)
        .and_then(|keymap| keymap.get("layer_count"));
    let layers = match layer_count {
        Some(&Value::Number(n)) if n.fract() == 0.0 && (1.0..=f64::from(DUMMY_MAX_LAYERS)).contains(&n) => {
            n as u8
        }
        _ => DUMMY_DEFAULT_LAYERS,
    };

    let mut keyboard = LoadedKeyboard::empty(definition);
    keyboard.is_dummy = true;
    keyboard.layers = layers;
    keyboard.macro_count = DUMMY_MACRO_COUNT;
    keyboard.macro_buffer_size = DUMMY_MACRO_BUFFER_SIZE;
    keyboard.macro_buffer = vec![0; usize::from(DUMMY_MACRO_BUFFER_SIZE)];
    keyboard.unlock_status = Some(UnlockStatus { unlocked: true, in_progress: false, keys: Vec::new() });
    apply_geometry(geometry, &mut keyboard)?;

    let bytes = keymap_bytes(layers, keyboard.rows, keyboard.cols)
        .filter(|_| keyboard.encoder_count <= MAX_ENCODERS)
        .ok_or(LoadCause::TooLarge)?;
    keyboard.keymap = vec![0; bytes / 2];
    keyboard.encoders = vec![[0; 2]; usize::from(layers) * keyboard.encoder_count as usize];
    Ok(keyboard)
}
