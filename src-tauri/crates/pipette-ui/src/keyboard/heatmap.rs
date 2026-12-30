// SPDX-License-Identifier: GPL-2.0-or-later
//! Which intensity a key's heatmap fill shows (src/renderer/components/
//! keyboard/heatmap-fill.ts).

use std::collections::HashMap;

use pipette_layout::MatrixPos;

use super::palette::{Hsl, palette_color_from_intensity};
use crate::theme::ColorScheme;

/// The presses of one matrix position.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HeatmapCell {
    pub total: f64,
    pub tap: f64,
    pub hold: f64,
}

/// The presses of the keyboard with their peaks, which scale the colours.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Heatmap {
    pub cells: HashMap<MatrixPos, HeatmapCell>,
    pub max_total: f64,
    pub max_tap: f64,
    pub max_hold: f64,
}

impl Heatmap {
    /// The outer (hold) rectangle of a tap/hold key, or the whole of any
    /// other key: the hold count where one was seen, else the total.
    pub fn outer_fill(&self, pos: MatrixPos, scheme: ColorScheme) -> Option<Hsl> {
        let cell = self.cells.get(&pos)?;
        if self.max_hold > 0. && cell.hold > 0. {
            return palette_color_from_intensity(cell.hold / self.max_hold, scheme);
        }
        if self.max_total > 0. && cell.total > 0. {
            return palette_color_from_intensity(cell.total / self.max_total, scheme);
        }
        None
    }

    /// The inner (tap) rectangle of a tap/hold key, only where a tap was
    /// seen.
    pub fn inner_fill(&self, pos: MatrixPos, scheme: ColorScheme) -> Option<Hsl> {
        if self.max_tap <= 0. {
            return None;
        }
        let cell = self.cells.get(&pos)?;
        if cell.tap <= 0. {
            return None;
        }
        palette_color_from_intensity(cell.tap / self.max_tap, scheme)
    }
}
