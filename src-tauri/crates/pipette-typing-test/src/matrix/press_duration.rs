// SPDX-License-Identifier: GPL-2.0-or-later
//! How long each key is held and whether presses overlapped, from the polled
//! pressed sets.
//!
//! A read of the matrix can stall, leaving a gap in which anything may have
//! happened. After such a gap the last press is no overlap reference, and a
//! press from before it reports no duration.

use std::collections::{BTreeSet, HashMap};

use pipette_stats::OBSERVATION_HOLE_MS;

use crate::analytics::AnalyticsEvent;
use crate::matrix::layers::MatrixKey;

/// A press as it is first seen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PressStart {
    pub ts_ms: f64,
    pub row: u32,
    pub col: u32,
    pub layer: u32,
    pub keycode: u16,
    pub overlap: Option<bool>,
    pub poll_gap_ms: Option<f64>,
}

/// What a frame says about the time since the one before.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameObservation {
    /// The gap was too long, or the clock went back.
    pub is_hole: bool,
    /// The gap, until the frame's first press takes it.
    pub gap_ms: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct PressDurationTracker<P> {
    presses: HashMap<MatrixKey, (PressStart, P)>,
    prev_frame_ts: Option<f64>,
    last_hole_ts: Option<f64>,
    last_press_key: Option<MatrixKey>,
}

impl<P> Default for PressDurationTracker<P> {
    fn default() -> Self {
        Self { presses: HashMap::new(), prev_frame_ts: None, last_hole_ts: None, last_press_key: None }
    }
}

impl<P: Clone> PressDurationTracker<P> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Call once per frame, before its presses.
    pub fn on_frame(&mut self, ts: f64) -> FrameObservation {
        let Some(prev) = self.prev_frame_ts.replace(ts) else {
            return FrameObservation { is_hole: false, gap_ms: None };
        };
        let gap = ts - prev;
        if gap > OBSERVATION_HOLE_MS || gap < 0.0 {
            self.last_hole_ts = Some(ts);
            self.last_press_key = None;
            return FrameObservation { is_hole: true, gap_ms: None };
        }
        FrameObservation { is_hole: false, gap_ms: Some(gap) }
    }

    /// Registers a press, in press order. Returns whether the press before
    /// is still held and the poll gap to report with this one.
    pub fn register_press(
        &mut self,
        key: MatrixKey,
        start: PressStart,
        prepared: P,
        pressed: &BTreeSet<MatrixKey>,
        frame: &mut FrameObservation,
    ) -> (Option<bool>, Option<f64>) {
        let overlap = self.last_press_key.filter(|_| !frame.is_hole).map(|last| pressed.contains(&last));
        self.last_press_key = Some(key);
        let poll_gap = if frame.is_hole { None } else { frame.gap_ms.take() };
        self.presses.insert(key, (start, prepared));
        (overlap, poll_gap)
    }

    /// The release event of a key, or `None` for an untracked key, a press
    /// from before a gap, or a duration that is not positive.
    pub fn resolve_release(&mut self, key: MatrixKey, ts: f64) -> Option<(P, AnalyticsEvent)> {
        let (press, prepared) = self.presses.remove(&key)?;
        if self.last_hole_ts.is_some_and(|hole| press.ts_ms < hole) {
            return None;
        }
        let duration_ms = ts - press.ts_ms;
        if duration_ms <= 0.0 {
            return None;
        }
        let event = AnalyticsEvent::MatrixRelease {
            row: press.row,
            col: press.col,
            layer: press.layer,
            keycode: press.keycode,
            ts,
            duration_ms,
        };
        Some((prepared, event))
    }

    pub fn reset(&mut self) {
        self.presses.clear();
        self.prev_frame_ts = None;
        self.last_hole_ts = None;
        self.last_press_key = None;
    }
}
