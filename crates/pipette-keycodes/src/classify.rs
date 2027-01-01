// SPDX-License-Identifier: GPL-2.0-or-later
//! What kind of key a name is, from its shape alone, so that it also answers
//! for keycodes of keyboards that are not connected.

use crate::lookup::{split_masked_layer_op, split_single_layer_op};

/// The groups the analysis ranking can be filtered by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeycodeGroup {
    Modifier,
    Char,
    LayerOp,
    Other,
}

/// How often a layer op activates its layer per recorded press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerOpKind {
    /// Every press does.
    Press,
    /// Only holding does; a tap sends the inner key.
    Hold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayerOpTarget {
    pub layer: u64,
    pub kind: LayerOpKind,
}

/// The layer a layer op activates.
pub fn get_layer_op_target(qmk_id: &str) -> Option<LayerOpTarget> {
    let (digits, kind) = match split_masked_layer_op(qmk_id) {
        Some((_, layer, _)) => (layer, LayerOpKind::Hold),
        None => (split_single_layer_op(qmk_id)?.1, LayerOpKind::Press),
    };
    let layer: f64 = digits.parse().ok()?;
    layer.is_finite().then_some(LayerOpTarget { layer: layer as u64, kind })
}

const MOD_MASKS: [&str; 25] = [
    "LCTL", "LSFT", "LALT", "LGUI", "RCTL", "RSFT", "RALT", "RGUI", "HYPR", "MEH", "LCA", "LSA", "LCG",
    "LSG", "LAG", "ALL", "LCAG", "LSAG", "RCA", "RCSG", "RCAG", "RSAG", "RHYPR", "RMEH", "RALL",
];

/// The names after `KC_` of the keys that are characters or act on text.
const CHAR_NAMES: &[&str] = &[
    "GRV",
    "MINS",
    "EQL",
    "LBRC",
    "RBRC",
    "BSLS",
    "SCLN",
    "QUOT",
    "COMM",
    "DOT",
    "SLSH",
    "NUHS",
    "NUBS",
    "TILD",
    "UNDS",
    "PLUS",
    "LCBR",
    "RCBR",
    "PIPE",
    "COLN",
    "DQUO",
    "LABK",
    "RABK",
    "QUES",
    "EXLM",
    "AT",
    "HASH",
    "DLR",
    "PERC",
    "CIRC",
    "AMPR",
    "ASTR",
    "LPRN",
    "RPRN",
    "ENT",
    "ENTER",
    "ESC",
    "ESCAPE",
    "BSPC",
    "BSPACE",
    "TAB",
    "SPC",
    "SPACE",
    "DEL",
    "DELETE",
    "INS",
    "INSERT",
    "HOME",
    "END",
    "PGUP",
    "PGDN",
    "PAGEUP",
    "PAGEDOWN",
    "UP",
    "DOWN",
    "LEFT",
    "RIGHT",
    "RGHT",
    "DN",
    "CAPS",
    "CAPSLOCK",
    "NLCK",
    "SLCK",
    "SCROLL",
    "NUMLOCK",
    "SCROLLLOCK",
    "APP",
    "APPLICATION",
    "MENU",
    "PSCR",
    "PRINT",
    "PAUSE",
    "PAUS",
    "BREAK",
    "BRK",
];

fn is_layer_op(qmk_id: &str) -> bool {
    let prefixed = ["LT", "LM", "MO", "DF", "PDF", "TG", "TT", "OSL", "TO"]
        .into_iter()
        .filter_map(|op| qmk_id.strip_prefix(op))
        .any(|rest| rest.starts_with(|c: char| c == '(' || c.is_ascii_digit()));
    prefixed || qmk_id == "QK_LAYER_LOCK" || qmk_id.starts_with("FN_MO")
}

fn is_modifier(qmk_id: &str) -> bool {
    let masked = MOD_MASKS
        .into_iter()
        .filter_map(|name| qmk_id.strip_prefix(name))
        .any(|rest| rest.starts_with('(') || rest.starts_with("_T("));
    let basic = qmk_id
        .strip_prefix("KC_L")
        .or_else(|| qmk_id.strip_prefix("KC_R"))
        .is_some_and(|name| ["CTL", "SFT", "ALT", "GUI", "SHIFT", "CTRL"].contains(&name));
    masked || qmk_id.starts_with("OSM(") || basic
}

fn is_char(name: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let letter_or_digit =
        name.len() == 1 && name.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit());
    let function = name.strip_prefix('F').is_some_and(|n| digits(n) && n.len() <= 2);
    let numpad = name.strip_prefix('P').is_some_and(|n| {
        !n.is_empty() && n.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
    });
    let international = ["JPN", "INT", "LANG", "KANA", "RO"].iter().any(|prefix| name.starts_with(prefix));
    letter_or_digit || function || numpad || international || CHAR_NAMES.contains(&name)
}

/// The group of a name; unknown ones are `Other`.
pub fn keycode_group(qmk_id: &str) -> KeycodeGroup {
    if ["", "KC_NO", "KC_TRNS", "KC_TRANS"].contains(&qmk_id) {
        KeycodeGroup::Other
    } else if is_layer_op(qmk_id) {
        KeycodeGroup::LayerOp
    } else if is_modifier(qmk_id) {
        KeycodeGroup::Modifier
    } else if qmk_id.strip_prefix("KC_").is_some_and(is_char) {
        KeycodeGroup::Char
    } else {
        KeycodeGroup::Other
    }
}
