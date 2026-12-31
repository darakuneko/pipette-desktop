// SPDX-License-Identifier: GPL-2.0-or-later
//! The QMK settings the app offers (`src/shared/qmk-settings-defs.json`), the
//! translation key of a field and the tapping term.

use pipette_js_json::Object;

use crate::js;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QmkFieldKind {
    Boolean,
    Integer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QmkSettingsField {
    pub kind: QmkFieldKind,
    pub title: &'static str,
    pub qsid: u16,
    pub width: Option<u8>,
    pub bit: Option<u8>,
    pub min: Option<u32>,
    pub max: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QmkSettingsTab {
    pub name: &'static str,
    pub fields: &'static [QmkSettingsField],
}

include!("../data/qmk_settings_defs.rs");

impl QmkSettingsField {
    /// The translation key, which a reworded title keeps.
    pub fn i18n_key(&self) -> String {
        qmk_settings_field_key(self.qsid, self.bit)
    }
}

/// `qmkSettingsField.q7`, `qmkSettingsField.q1_b0`.
pub fn qmk_settings_field_key(qsid: u16, bit: Option<u8>) -> String {
    let bit = bit.map(|b| format!("_b{b}")).unwrap_or_default();
    format!("qmkSettingsField.q{qsid}{bit}")
}

/// QSID of `TAPPING_TERM`.
pub const QSID_TAPPING_TERM: u16 = 7;
/// QMK's `TAPPING_TERM` when not configured.
pub const DEFAULT_TAPPING_TERM_MS: u16 = 200;
/// The longest the typing analytics wait to tell a tap from a hold.
pub const MAX_TAP_HOLD_DEFER_MS: u32 = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TappingTerm {
    pub term_ms: u16,
    /// Whether the keyboard's settings supplied the value.
    pub reported: bool,
}

/// `TAPPING_TERM` from a keyboard's QMK settings values, `qsid` text to
/// little-endian bytes. A missing, short or zero value gives the default.
pub fn resolve_tapping_term(values: Option<&Object>) -> TappingTerm {
    let unreported = TappingTerm { term_ms: DEFAULT_TAPPING_TERM_MS, reported: false };
    let bytes = values.and_then(|v| v.get(&QSID_TAPPING_TERM.to_string()));
    if !js::length(bytes).is_some_and(|len| len >= 2) {
        return unreported;
    }
    let byte = |i| js::to_int32(js::to_number(js::element(bytes, i).as_ref()));
    let value = ((byte(0) | (byte(1) << 8)) & 0xffff) as u16;
    if value == 0 { unreported } else { TappingTerm { term_ms: value, reported: true } }
}

/// `tapping_term` with the keyboard it belongs to, when a live keyboard is
/// connected: not a file, and one whose `uid` is known.
pub fn resolve_connected_tapping_term(
    has_connected_device: bool,
    is_pipette_file: bool,
    uid: Option<&str>,
    tapping_term: TappingTerm,
) -> Option<(&str, TappingTerm)> {
    if !has_connected_device || is_pipette_file {
        return None;
    }
    let uid = uid.filter(|uid| !uid.is_empty() && *uid != "0x0")?;
    Some((uid, tapping_term))
}
