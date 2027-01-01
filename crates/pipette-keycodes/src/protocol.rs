// SPDX-License-Identifier: GPL-2.0-or-later
//! The number tables of the two protocol numberings. Protocol 6 has its own;
//! every other protocol value uses the numbering of protocol 5.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use crate::data::{v5, v6};

/// Protocol 5 gives keys that it has no number for stand-ins from here.
pub(crate) const V5_STAND_IN_MIN: i64 = 0x9990;

pub(crate) struct Numbers {
    /// Names and numbers in table order.
    pub list: &'static [(&'static str, u32)],
    by_name: HashMap<&'static str, i64>,
    /// Outer numbers of the masked keycodes.
    pub masked: HashSet<i64>,
    /// Outer number of a masked keycode to its name (`LT1(kc)`).
    pub templates: HashMap<i64, &'static str>,
    /// Start of the layer-mod range.
    pub lm_base: i64,
    pub lm_shift: u32,
    pub lm_mask: i64,
    /// Last number of the layer-mod range.
    pub lm_max: i64,
}

impl Numbers {
    fn new(list: &'static [(&'static str, u32)]) -> Self {
        let by_name: HashMap<_, _> = list.iter().map(|&(name, code)| (name, i64::from(code))).collect();
        let templates: HashMap<_, _> = list
            .iter()
            .filter(|(name, _)| name.ends_with("(kc)"))
            .map(|&(name, code)| (i64::from(code), name))
            .collect();
        let of = |name: &str| by_name.get(name).copied().unwrap_or_default();
        let lm_base = of("QK_LAYER_MOD");
        let lm_shift = of("QMK_LM_SHIFT") as u32;
        let lm_mask = of("QMK_LM_MASK");
        Numbers {
            list,
            masked: templates.keys().copied().collect(),
            templates,
            lm_base,
            lm_shift,
            lm_mask,
            lm_max: lm_base | (0x0f << lm_shift) | lm_mask,
            by_name,
        }
    }

    pub(crate) fn get(&self, name: &str) -> Option<i64> {
        self.by_name.get(name).copied()
    }

    /// The number of a name that both tables are known to have.
    pub(crate) fn code(&self, name: &str) -> i64 {
        self.get(name).unwrap_or_default()
    }

    /// Whether `code` only stands for a key that the protocol has no number
    /// for. Protocol 6 has no such numbers.
    pub(crate) fn is_stand_in(&self, code: i64) -> bool {
        code >= V5_STAND_IN_MIN && self.list.iter().any(|&(_, number)| i64::from(number) == code)
    }

    pub(crate) fn is_layer_mod(&self, code: i64) -> bool {
        (self.lm_base..=self.lm_max).contains(&code)
    }
}

static V5: LazyLock<Numbers> = LazyLock::new(|| Numbers::new(v5::KC));
static V6: LazyLock<Numbers> = LazyLock::new(|| Numbers::new(v6::KC));

pub(crate) fn numbers(protocol: i32) -> &'static Numbers {
    if protocol == 6 { &V6 } else { &V5 }
}

/// The low 32 bits of `v`, as JavaScript's bit operators see it.
pub(crate) fn int32(v: i64) -> i32 {
    v as i32
}
