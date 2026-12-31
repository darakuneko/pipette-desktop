// SPDX-License-Identifier: GPL-2.0-or-later
//! Picking a keycode into a field that may hold a masked key, as the editors'
//! dialogs do (src/renderer/hooks/useMaskedKeycodeSelection.ts): a masked
//! keycode is picked first, then the key or modifiers inside it.

use pipette_keycodes::{Keycode, KeycodeTable};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaskPart {
    Outer,
    Inner,
}

/// What a pick asks of the owner of the field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MaskedUpdate {
    /// The field's new keycode.
    pub code: i64,
    /// The field is done and the picker closes.
    pub commit: bool,
}

/// The masked keycode being filled in, if any.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MaskedSelection {
    mask: Option<i64>,
    part: Option<MaskPart>,
}

impl MaskedSelection {
    /// The selection for a field that opens holding `code`.
    pub fn for_field(table: &KeycodeTable, code: Option<i64>) -> Self {
        match code {
            Some(code) if code != 0 && table.is_mask(&table.serialize(code)) => {
                Self::editing(code, MaskPart::Inner)
            }
            _ => Self::default(),
        }
    }

    /// The selection after a press on one part of a masked field.
    pub fn editing(code: i64, part: MaskPart) -> Self {
        Self { mask: Some(code), part: Some(part) }
    }

    pub fn set_part(&mut self, part: MaskPart) {
        self.part = Some(part);
    }

    pub fn part(&self) -> Option<MaskPart> {
        self.part
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    fn inner_of(&self) -> Option<i64> {
        self.mask.filter(|_| self.part == Some(MaskPart::Inner))
    }

    /// Only basic keycodes are offered.
    pub fn mask_only(&self, table: &KeycodeTable) -> bool {
        self.inner_of().is_some_and(|mask| !table.is_lm_keycode(mask))
    }

    /// The modifiers of an `LM` key are offered.
    pub fn lm_mode(&self, table: &KeycodeTable) -> bool {
        self.inner_of().is_some_and(|mask| table.is_lm_keycode(mask))
    }

    fn pick(&mut self, table: &KeycodeTable, keycode: &Keycode, commit: bool) -> MaskedUpdate {
        let picked = table.deserialize(&keycode.qmk_id);
        if let Some(mask) = self.inner_of() {
            let code = if table.is_lm_keycode(mask) {
                let bits = table.resolve("QMK_LM_MASK").unwrap_or(0x1f);
                (mask & !bits) | (picked & bits)
            } else {
                (mask & 0xff00) | (picked & 0x00ff)
            };
            if commit {
                self.clear();
            } else {
                self.mask = Some(code);
            }
            return MaskedUpdate { code, commit };
        }
        if keycode.masked {
            // The key inside is still to be picked.
            *self = Self::editing(picked, MaskPart::Inner);
            return MaskedUpdate { code: picked, commit: false };
        }
        self.clear();
        MaskedUpdate { code: picked, commit }
    }

    /// A single click: with quick select it also finishes the field.
    pub fn click(&mut self, table: &KeycodeTable, keycode: &Keycode, quick_select: bool) -> MaskedUpdate {
        self.pick(table, keycode, quick_select)
    }

    /// A double click, which finishes the field.
    pub fn double_click(&mut self, table: &KeycodeTable, keycode: &Keycode) -> MaskedUpdate {
        self.pick(table, keycode, true)
    }
}
