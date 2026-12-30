// SPDX-License-Identifier: GPL-2.0-or-later
//! The names and keycode fields of each favorite type.

pub use pipette_keyboard_stores::FavoriteType;

/// The types whose entries a keyboard file holds.
pub(crate) const ENTRY_TYPES: [FavoriteType; 4] =
    [FavoriteType::TapDance, FavoriteType::Combo, FavoriteType::KeyOverride, FavoriteType::AltRepeatKey];

/// The category of a type in an export file.
pub fn export_key(ty: FavoriteType) -> &'static str {
    match ty {
        FavoriteType::Macro => "macro",
        FavoriteType::TapDance => "td",
        FavoriteType::Combo => "combo",
        FavoriteType::KeyOverride => "ko",
        FavoriteType::AltRepeatKey => "ark",
    }
}

/// The type of an export file category.
pub fn type_of_export_key(key: &str) -> Option<FavoriteType> {
    FavoriteType::ALL.into_iter().find(|&ty| export_key(ty) == key)
}

/// The fields of a type's entry that hold keycodes. Macro data names its
/// keycodes inside its actions.
pub fn keycode_fields(ty: FavoriteType) -> &'static [&'static str] {
    match ty {
        FavoriteType::TapDance => &["onTap", "onHold", "onDoubleTap", "onTapHold"],
        FavoriteType::Macro => &[],
        FavoriteType::Combo => &["key1", "key2", "key3", "key4", "output"],
        FavoriteType::KeyOverride => &["triggerKey", "replacementKey"],
        FavoriteType::AltRepeatKey => &["lastKey", "altKey"],
    }
}
