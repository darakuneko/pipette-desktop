// SPDX-License-Identifier: GPL-2.0-or-later
//! The VIA/Vial protocol of a Vial keyboard over 32-byte raw HID reports.
//!
//! [`Protocol`] sends the commands over a blocking [`Transport`], so it runs
//! on a worker thread. [`load_keyboard`] reads everything a connected keyboard
//! holds and [`run_probe_sequence`] the subset the layout picker needs; both
//! return raw numbers and bytes.
//!
//! Byte order is mixed, as in the firmware: keycodes, keymap offsets, macro
//! offsets and layout options are big-endian; the Vial protocol version,
//! keyboard UID, definition block index, dynamic entries and QMK settings are
//! little-endian.

mod constants;
mod definition;
mod error;
mod keymap;
mod loaded;
mod loader;
mod probe;
mod protocol;
mod qmk_settings;
mod transport;
mod types;
mod unlock;

pub use constants::*;
pub use definition::{
    Definition, DefinitionError, MAX_COMPRESSED_SIZE, MAX_DECOMPRESSED_SIZE, decompress_definition,
};
pub use error::ProtocolError;
pub use loaded::{ConnectionWarning, Lighting, LoadedKeyboard};
pub use loader::{
    Geometry, GeometryFn, LoadCause, LoadError, LoadEvent, LoadFailure, LoadPhase, load_dummy, load_keyboard,
};
pub use probe::{ProbeError, ProbeGeometry, ProbeGeometryFn, ProbeResult, run_probe_sequence};
pub use protocol::Protocol;
pub use qmk_settings::{MAX_SETTING_WIDTH, normalize_qmk_setting_data, qmk_setting_width};
pub use transport::{ProbeHandle, Sleeper, ThreadSleeper, Transport};
pub use types::{
    AltRepeatKeyEntry, ComboEntry, DynamicEntryCounts, KeyOverrideEntry, KeyboardId, TapDanceEntry,
    UnlockStatus, VialRgbInfo, VialRgbMode,
};
pub use unlock::{UNLOCK_MAX_CONSECUTIVE_ERRORS, UNLOCK_POLL_INTERVAL, UnlockStep, UnlockTracker};

pub use pipette_hid::HidError;
pub use pipette_protocol::{MSG_LEN, Report};
