// SPDX-License-Identifier: GPL-2.0-or-later
//! Trimming a QMK setting response to the setting's width
//! (`src/shared/qmk-settings-normalize.ts`).

include!("../data/qmk_setting_widths.rs");

/// Widest value of any setting, and the width taken for an unknown QSID.
pub const MAX_SETTING_WIDTH: usize = 4;

/// Bytes of the value of `qsid`.
pub fn qmk_setting_width(qsid: u16) -> usize {
    QMK_SETTING_WIDTHS
        .iter()
        .find(|(id, _)| *id == qsid)
        .map_or(MAX_SETTING_WIDTH, |&(_, width)| usize::from(width))
}

/// The value bytes of a `qmk_settings_get` response; the rest is padding.
pub fn normalize_qmk_setting_data(qsid: u16, data: &[u8]) -> Vec<u8> {
    data[..data.len().min(qmk_setting_width(qsid))].to_vec()
}
