// SPDX-License-Identifier: GPL-2.0-or-later
//! The values of one QMK settings tab while they are edited (`QmkSettings.tsx`
//! and `qmk_settings.py`): a setting is read as a little endian number of its
//! width, several booleans share one number, and only what differs from what
//! was read is written back. A setting that could not be read is unknown: it
//! takes no edit and is never written.

use std::collections::BTreeMap;

use pipette_keyboard_data::qmk_settings::{
    QMK_SETTINGS_TABS, QmkFieldKind, QmkSettingsField, QmkSettingsTab,
};

/// The settings tab called `name`.
pub fn tab(name: &str) -> Option<&'static QmkSettingsTab> {
    QMK_SETTINGS_TABS.iter().find(|tab| tab.name == name)
}

/// The bytes of the number of `qsid`: the width of its first field.
pub fn width(qsid: u16) -> usize {
    let field = QMK_SETTINGS_TABS.iter().flat_map(|t| t.fields).find(|f| f.qsid == qsid);
    usize::from(field.and_then(|f| f.width).unwrap_or(1))
}

/// Whether the number of `qsid` is several booleans, a bit each.
fn is_bits(qsid: u16) -> bool {
    let mut fields = QMK_SETTINGS_TABS.iter().flat_map(|t| t.fields);
    fields.any(|f| f.qsid == qsid && f.kind == QmkFieldKind::Boolean)
}

fn number(data: &[u8], width: usize) -> u32 {
    data.iter().take(width.min(4)).rev().fold(0, |value, &byte| (value << 8) | u32::from(byte))
}

fn bytes(value: u32, width: usize) -> Vec<u8> {
    let mut all = value.to_le_bytes().to_vec();
    all.resize(width, 0);
    all
}

/// The values of the settings of one tab, by QSID.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct QmkForm {
    /// What the keyboard holds; a QSID that is absent is unknown.
    read: BTreeMap<u16, u32>,
    edited: BTreeMap<u16, u32>,
}

impl QmkForm {
    /// Takes what was read of `qsid`; `None`, or no bytes, when it could not
    /// be read. What was typed for it is gone.
    pub fn set_read(&mut self, qsid: u16, data: Option<&[u8]>) {
        match data.filter(|data| !data.is_empty()) {
            Some(data) => {
                let value = number(data, width(qsid));
                self.read.insert(qsid, value);
                self.edited.insert(qsid, value);
            }
            None => {
                self.read.remove(&qsid);
                self.edited.remove(&qsid);
            }
        }
    }

    /// The edited value; `None` for an unknown setting.
    pub fn value(&self, qsid: u16) -> Option<u32> {
        self.edited.get(&qsid).copied()
    }

    /// Whether a boolean field is on; `None` for an unknown setting.
    pub fn is_on(&self, field: &QmkSettingsField) -> Option<bool> {
        self.value(field.qsid).map(|value| (value >> field.bit.unwrap_or(0)) & 1 != 0)
    }

    /// Turns a boolean field on or off; the other bits of its number stay.
    pub fn set_on(&mut self, field: &QmkSettingsField, on: bool) {
        let bit = 1 << field.bit.unwrap_or(0);
        if let Some(value) = self.edited.get_mut(&field.qsid) {
            *value = if on { *value | bit } else { *value & !bit };
        }
    }

    /// Sets an integer field, kept within its range.
    pub fn set_number(&mut self, field: &QmkSettingsField, value: i64) {
        let min = i64::from(field.min.unwrap_or(0));
        let max = i64::from(field.max.unwrap_or(u32::MAX)).max(min);
        if let Some(edited) = self.edited.get_mut(&field.qsid) {
            *edited = u32::try_from(value.clamp(min, max)).unwrap_or(0);
        }
    }

    /// What a Save writes, in QSID order.
    pub fn changes(&self) -> Vec<(u16, Vec<u8>)> {
        self.edited
            .iter()
            .filter(|(qsid, value)| self.read.get(qsid) != Some(value))
            .map(|(&qsid, &value)| (qsid, bytes(value, width(qsid))))
            .collect()
    }

    pub fn has_changes(&self) -> bool {
        self.edited.iter().any(|(qsid, value)| self.read.get(qsid) != Some(value))
    }

    /// The bits of `qsid` a Save is to change: of several booleans those
    /// turned on or off, so that the others stay as the keyboard now has them.
    pub fn mask(&self, qsid: u16) -> Vec<u8> {
        let changed = match (self.read.get(&qsid), self.edited.get(&qsid)) {
            (Some(read), Some(edited)) if is_bits(qsid) => read ^ edited,
            _ => u32::MAX,
        };
        bytes(changed, width(qsid))
    }

    /// The keyboard holds `now` after a Save of `sent` of `qsid`; what was
    /// changed here since stays.
    pub fn written(&mut self, qsid: u16, sent: &[u8], now: &[u8]) {
        let (sent, now) = (number(sent, width(qsid)), number(now, width(qsid)));
        if let Some(edited) = self.edited.get_mut(&qsid) {
            let since = *edited ^ sent;
            if is_bits(qsid) {
                *edited = (now & !since) | (*edited & since);
            } else if since == 0 {
                *edited = now;
            }
        }
        self.read.insert(qsid, now);
    }

    /// Drops what was typed.
    pub fn revert(&mut self) {
        self.edited = self.read.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(tab_name: &str, qsid: u16, bit: Option<u8>) -> &'static QmkSettingsField {
        tab(tab_name).unwrap().fields.iter().find(|f| f.qsid == qsid && f.bit == bit).unwrap()
    }

    #[test]
    fn numbers_keep_their_width_little_endian() {
        // The tapping term is two bytes, the Magic bits four, Auto Shift one.
        assert_eq!((width(7), width(21), width(3)), (2, 4, 1));
        let mut form = QmkForm::default();
        form.set_read(7, Some(&[0x2c, 0x01, 0xff]));
        assert_eq!(form.value(7), Some(300));
        form.set_number(field("Tap-Hold", 7, None), 513);
        assert_eq!(form.changes(), [(7, vec![0x01, 0x02])]);
        form.set_read(21, Some(&[0, 0, 0, 0x80]));
        assert_eq!(form.value(21), Some(0x8000_0000));
    }

    #[test]
    fn a_boolean_changes_its_bit_alone() {
        let mut form = QmkForm::default();
        form.set_read(21, Some(&[0b101, 0, 0, 0]));
        let second = field("Magic", 21, Some(1));
        assert_eq!(form.is_on(second), Some(false));
        form.set_on(second, true);
        assert_eq!(form.changes(), [(21, vec![0b111, 0, 0, 0])]);
        form.set_on(second, false);
        assert!(!form.has_changes());
    }

    #[test]
    fn an_unknown_setting_takes_no_edit_and_is_never_written() {
        let mut form = QmkForm::default();
        form.set_read(21, None);
        form.set_read(7, Some(&[]));
        form.set_on(field("Magic", 21, Some(1)), true);
        form.set_number(field("Tap-Hold", 7, None), 200);
        assert_eq!((form.value(21), form.value(7)), (None, None));
        assert!(!form.has_changes());
    }

    #[test]
    fn integers_stay_in_range_and_revert_drops_them() {
        let mut form = QmkForm::default();
        let term = field("Tap-Hold", 7, None);
        form.set_read(7, Some(&[200, 0]));
        form.set_number(term, 1_000_000);
        assert_eq!(form.value(7), Some(term.max.unwrap()));
        form.set_number(term, -5);
        assert_eq!(form.value(7), Some(term.min.unwrap_or(0)));
        form.revert();
        assert_eq!(form.value(7), Some(200));
        form.written(7, &[100, 0], &[100, 0]);
        assert!(form.has_changes(), "the edit differs from what was written");
    }
}
