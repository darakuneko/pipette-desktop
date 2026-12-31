// SPDX-License-Identifier: GPL-2.0-or-later
//! The typing view's heatmap: the presses of the last few minutes, fading out
//! toward the edge of the window.
//!
//! The owner polls the matrix heatmap every [`TYPING_HEATMAP_POLL_MS`] with
//! `since = now - window` and passes what it reads.

use std::collections::VecDeque;

use indexmap::IndexMap;

pub const TYPING_HEATMAP_DEFAULT_WINDOW_MIN: f64 = 5.0;
pub const TYPING_HEATMAP_POLL_MS: f64 = 5000.0;
/// The window over the time constant of the decay.
const WINDOW_TO_TAU_RATIO: f64 = 5.0;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct HeatmapCell {
    pub total: f64,
    pub tap: f64,
    pub hold: f64,
}

/// Cells by `"row,col"`.
pub type HeatmapCells = IndexMap<String, HeatmapCell>;

#[derive(Debug, Clone)]
struct Sample {
    ts_ms: f64,
    deltas: HeatmapCells,
}

#[derive(Debug, Clone)]
pub struct HeatmapWindow {
    window_ms: f64,
    samples: VecDeque<Sample>,
    /// The raw totals of the read before.
    previous: HeatmapCells,
    peak: HeatmapCell,
}

impl HeatmapWindow {
    pub fn new(window_ms: f64) -> Self {
        Self {
            window_ms,
            samples: VecDeque::new(),
            previous: HeatmapCells::new(),
            peak: HeatmapCell::default(),
        }
    }

    /// The highest values seen, which the colours are scaled by.
    pub fn peak(&self) -> HeatmapCell {
        self.peak
    }

    /// The first read: all of it counts as pressed now.
    pub fn start(&mut self, heat: &HeatmapCells, now_ms: f64) -> HeatmapCells {
        let mut initial = HeatmapCells::new();
        for (key, &cell) in heat {
            if cell.total > 0.0 || cell.tap > 0.0 || cell.hold > 0.0 {
                initial.insert(key.clone(), cell);
                self.previous.insert(key.clone(), cell);
            }
        }
        if !initial.is_empty() {
            self.samples.push_back(Sample { ts_ms: now_ms, deltas: initial });
        }
        self.counters(now_ms)
    }

    fn delta(&mut self, heat: &HeatmapCells) -> HeatmapCells {
        let mut delta = HeatmapCells::new();
        for (key, &cell) in heat {
            let prev = self.previous.get(key).copied().unwrap_or_default();
            let new = HeatmapCell {
                total: crate::js::max(0.0, cell.total - prev.total),
                tap: crate::js::max(0.0, cell.tap - prev.tap),
                hold: crate::js::max(0.0, cell.hold - prev.hold),
            };
            self.previous.insert(key.clone(), cell);
            if new.total > 0.0 || new.tap > 0.0 || new.hold > 0.0 {
                delta.insert(key.clone(), new);
            }
        }
        // A key that left the query is new when it comes back.
        self.previous.retain(|key, _| heat.contains_key(key));
        delta
    }

    /// A later read, made at `now_ms`: what is new since the one before is a
    /// sample. Returns the faded counts.
    pub fn poll(&mut self, heat: &HeatmapCells, now_ms: f64) -> HeatmapCells {
        let cutoff = now_ms - self.window_ms;
        while self.samples.front().is_some_and(|s| s.ts_ms < cutoff) {
            self.samples.pop_front();
        }
        let delta = self.delta(heat);
        if !delta.is_empty() {
            self.samples.push_back(Sample { ts_ms: now_ms, deltas: delta });
        }
        self.counters(now_ms)
    }

    fn counters(&mut self, now_ms: f64) -> HeatmapCells {
        let tau = self.window_ms / WINDOW_TO_TAU_RATIO;
        let mut counters = HeatmapCells::new();
        for sample in &self.samples {
            let age = crate::js::max(0.0, now_ms - sample.ts_ms);
            let weight = libm::exp(-age * std::f64::consts::LN_2 / tau);
            for (key, delta) in &sample.deltas {
                let cell = counters.entry(key.clone()).or_default();
                cell.total += delta.total * weight;
                cell.tap += delta.tap * weight;
                cell.hold += delta.hold * weight;
            }
        }
        for cell in counters.values() {
            self.peak.total = self.peak.total.max(cell.total);
            self.peak.tap = self.peak.tap.max(cell.tap);
            self.peak.hold = self.peak.hold.max(cell.hold);
        }
        counters
    }
}
