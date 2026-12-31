// SPDX-License-Identifier: GPL-2.0-or-later
//! The layer switches of the keys held down. A key's target is fixed when it
//! is pressed, as QMK keeps a held key's action.

use std::collections::{BTreeSet, HashMap};

use crate::matrix::layers::MatrixKey;

#[derive(Debug, Clone, Default)]
pub struct MatrixLayerLatch {
    targets: HashMap<MatrixKey, Option<u32>>,
}

impl MatrixLayerLatch {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records the layer a press switches to, `None` for another key.
    pub fn latch(&mut self, key: MatrixKey, target: Option<u32>) {
        self.targets.insert(key, target);
    }

    pub fn release(&mut self, key: MatrixKey) {
        self.targets.remove(&key);
    }

    pub fn clear(&mut self) {
        self.targets.clear();
    }

    /// The base layer and every held switch's layer, highest first.
    pub fn active_layers(&self, base_layer: u32) -> Vec<u32> {
        let mut layers: BTreeSet<u32> = self.targets.values().flatten().copied().collect();
        layers.insert(base_layer);
        layers.into_iter().rev().collect()
    }

    /// The layer the indicator shows: the highest active one.
    pub fn display_layer(&self, base_layer: u32) -> u32 {
        self.targets.values().flatten().copied().fold(base_layer, u32::max)
    }
}
