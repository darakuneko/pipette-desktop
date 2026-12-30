// SPDX-License-Identifier: GPL-2.0-or-later
//! Layout options: the definition's labels and the bit-packed value that
//! says which choice of each is in use. VIA packs them in reverse order, the
//! last label in the lowest bits.

use std::collections::BTreeMap;

use pipette_js_json::{Value, js_string};

/// The chosen option per layout index.
pub type LayoutOptionValues = BTreeMap<u32, u32>;

/// One entry of the definition's `layouts.labels`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayoutLabel {
    /// An on/off option: its name.
    Toggle(String),
    /// `[name, choice0, choice1, ...]`.
    Select(Vec<String>),
    /// Neither a string nor an array; it takes no bits.
    Invalid,
}

impl LayoutLabel {
    pub fn from_value(value: &Value) -> Self {
        match value {
            Value::String(name) => Self::Toggle(name.to_string_lossy().into_owned()),
            Value::Array(items) => Self::Select(items.iter().map(|item| js_string(Some(item))).collect()),
            _ => Self::Invalid,
        }
    }
}

/// A layout option: `labels` is `[name]` for an on/off option and
/// `[name, choice0, choice1, ...]` for a select.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutOption {
    pub index: u32,
    pub labels: Vec<String>,
    /// Set for a label that is neither a string nor an array.
    pub invalid: bool,
}

/// The definition's labels as options; empty without labels.
pub fn parse_layout_labels(labels: Option<&[LayoutLabel]>) -> Vec<LayoutOption> {
    labels
        .unwrap_or_default()
        .iter()
        .zip(0..)
        .map(|(label, index)| {
            let (labels, invalid) = match label {
                LayoutLabel::Toggle(name) => (vec![name.clone()], false),
                LayoutLabel::Select(labels) => (labels.clone(), false),
                LayoutLabel::Invalid => (Vec::new(), true),
            };
            LayoutOption { index, labels, invalid }
        })
        .collect()
}

/// The bits needed to number `choices` choices.
fn choice_bits(choices: usize) -> u32 {
    match u32::try_from(choices) {
        Ok(choices) if choices > 1 => u32::BITS - (choices - 1).leading_zeros(),
        _ => 0,
    }
}

/// The bits an option takes. A label list of length 0 or 1 takes one bit.
pub fn option_bits(option: &LayoutOption) -> u32 {
    if option.invalid {
        0
    } else if option.labels.len() <= 1 {
        1
    } else {
        choice_bits(option.labels.len() - 1)
    }
}

/// The low `bits` bits set, with JavaScript's shift count taken mod 32.
fn mask(bits: u32) -> i32 {
    1i32.wrapping_shl(bits).wrapping_sub(1)
}

fn field(packed: u32, offset: u32, bits: u32) -> u32 {
    (packed.wrapping_shr(offset) as i32 & mask(bits)) as u32
}

/// Unpacks a packed value into the chosen option per label. A negative value
/// stands for "not loaded" and gives no options.
///
/// An array label takes its bits from its choice count, so an array holding
/// only a name takes none here, while [`unpack_layout_options`] gives it one.
pub fn decode_layout_options(packed: i64, labels: &[LayoutLabel]) -> LayoutOptionValues {
    let mut result = LayoutOptionValues::new();
    if packed < 0 {
        return result;
    }
    // ToUint32: the value mod 2^32.
    let packed = packed as u32;
    let mut offset = 0u32;
    for (index, label) in labels.iter().enumerate().rev() {
        let bits = match label {
            LayoutLabel::Toggle(_) => 1,
            LayoutLabel::Select(labels) => choice_bits(labels.len().saturating_sub(1)),
            LayoutLabel::Invalid => 0,
        };
        result.insert(index as u32, field(packed, offset, bits));
        offset = offset.wrapping_add(bits);
    }
    result
}

/// Unpacks a packed value into the chosen option per option index.
///
/// Every list of at most one label takes one bit, so an array holding only a
/// name takes one here, while [`decode_layout_options`] gives it none.
pub fn unpack_layout_options(packed: i64, options: &[LayoutOption]) -> LayoutOptionValues {
    let mut result = LayoutOptionValues::new();
    if packed < 0 {
        return result;
    }
    let packed = packed as u32;
    let mut offset = 0u32;
    for option in options.iter().rev() {
        let bits = option_bits(option);
        result.insert(option.index, field(packed, offset, bits));
        offset = offset.wrapping_add(bits);
    }
    result
}

/// Packs the chosen options. The result is the signed 32-bit integer
/// JavaScript's bit operators give, so it is negative when bit 31 is set.
pub fn pack_layout_options(values: &LayoutOptionValues, options: &[LayoutOption]) -> i32 {
    let mut packed = 0i32;
    let mut offset = 0u32;
    for option in options.iter().rev() {
        let bits = option_bits(option);
        let value = values.get(&option.index).copied().unwrap_or(0) as i32;
        packed |= (value & mask(bits)).wrapping_shl(offset);
        offset = offset.wrapping_add(bits);
    }
    packed
}
