// SPDX-License-Identifier: GPL-2.0-or-later
//! What one polled frame of the matrix does: layer switches, the layer
//! indicator, and the analytics events of its presses and releases.

use std::collections::BTreeSet;

use pipette_js_json::JsString;
use pipette_keycodes::KeycodeTable;

use crate::analytics::{AnalyticsEvent, AnalyticsHooks, KeystrokeKind, MatrixPress, Registration};
use crate::config::TypingTestConfig;
use crate::expected_char::{derive_expected_char, derive_mistake_key};
use crate::matrix::char_map::is_tap_keycode;
use crate::matrix::latch::MatrixLayerLatch;
use crate::matrix::layers::{
    KeymapLookup, MatrixKey, extract_switch_layer, matrix_frame_edges, resolve_effective_code_with_layer,
};
use crate::matrix::press_duration::{PressDurationTracker, PressStart};
use crate::matrix::queue::MatrixAnalyticsQueue;
use crate::run_state::TypingTestState;

/// One poll of the matrix.
pub struct MatrixFrame<'a> {
    pub pressed: &'a BTreeSet<MatrixKey>,
    pub keymap: &'a dyn KeymapLookup,
    pub keycodes: &'a KeycodeTable,
    pub now_ms: f64,
    /// A background poll outside the test view: the layer indicator is not
    /// updated.
    pub ambient: bool,
}

/// The run the presses are typed into.
pub struct FrameRun<'a> {
    pub state: &'a TypingTestState,
    pub config: &'a TypingTestConfig,
    pub language: &'a str,
    pub base_layer: u32,
    pub window_focused: bool,
    pub tapping_term_ms: f64,
}

#[derive(Debug, Clone)]
pub struct MatrixTracker<P> {
    effective_layer: u32,
    prev_pressed: BTreeSet<MatrixKey>,
    latch: MatrixLayerLatch,
    queue: MatrixAnalyticsQueue<P>,
    duration: PressDurationTracker<P>,
}

impl<P> Default for MatrixTracker<P> {
    fn default() -> Self {
        Self {
            effective_layer: 0,
            prev_pressed: BTreeSet::new(),
            latch: MatrixLayerLatch::default(),
            queue: MatrixAnalyticsQueue::default(),
            duration: PressDurationTracker::default(),
        }
    }
}

impl<P: Clone> MatrixTracker<P> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn effective_layer(&self) -> u32 {
        self.effective_layer
    }

    /// Updates the indicator for another base layer; a held switch keeps it
    /// on its own target.
    pub fn apply_base_layer(&mut self, layer: u32) {
        self.effective_layer = self.latch.display_layer(layer);
    }

    /// Handles the presses and releases since the frame before, by row then
    /// column.
    pub fn process_frame<H: AnalyticsHooks<Prepared = P>>(
        &mut self,
        frame: &MatrixFrame<'_>,
        run: &FrameRun<'_>,
        hooks: &mut H,
    ) {
        let ts = frame.now_ms;
        // A deadline that has passed fires before the frame.
        self.queue.expire(ts, hooks);
        let base = run.base_layer;
        let mut observation = self.duration.on_frame(ts);

        for edge in matrix_frame_edges(&self.prev_pressed, frame.pressed) {
            let key = edge.key;
            if !edge.is_press {
                self.latch.release(key);
                self.queue.resolve_release(key, ts, hooks);
                if let Some((prepared, event)) = self.duration.resolve_release(key, ts) {
                    hooks.emit(prepared, event);
                }
                continue;
            }

            let layers = self.latch.active_layers(base);
            let (row, col) = key;
            let Some((code, layer)) =
                resolve_effective_code_with_layer(row, col, frame.keymap, &layers, base)
            else {
                continue;
            };
            self.latch.latch(key, extract_switch_layer(frame.keycodes, code));

            // Decided at the press, not when it leaves the queue.
            let Some(prepared) = hooks.prepare(KeystrokeKind::Matrix, run.window_focused) else {
                continue;
            };
            // The matrix is polled without focus too; the run log only gets
            // presses made into the focused window.
            if run.window_focused {
                let expected = || -> Option<JsString> {
                    derive_expected_char(run.state, run.config, run.language, None)
                };
                let mistake = || derive_mistake_key(run.state, run.config, run.language, None);
                hooks.note_registration(Registration {
                    run_id: &run.state.run_id,
                    row,
                    col,
                    ts,
                    word_index: run.state.current_word_index,
                    expected_char: &expected,
                    mistake_key: &mistake,
                    window_focused: run.window_focused,
                });
            }
            let mut start =
                PressStart { ts_ms: ts, row, col, layer, keycode: code, overlap: None, poll_gap_ms: None };
            (start.overlap, start.poll_gap_ms) =
                self.duration.register_press(key, start, prepared.clone(), frame.pressed, &mut observation);
            if is_tap_keycode(code) {
                self.queue.push_pending(prepared, start, key, run.tapping_term_ms);
            } else {
                let event = AnalyticsEvent::Matrix(MatrixPress {
                    row,
                    col,
                    layer,
                    keycode: code,
                    ts,
                    action: None,
                    overlap: start.overlap,
                    poll_gap_ms: start.poll_gap_ms,
                    typed_ts: ts,
                });
                if self.queue.is_empty() {
                    hooks.emit(prepared, event);
                } else {
                    self.queue.push_resolved(event, prepared);
                }
            }
        }

        if !frame.ambient {
            self.effective_layer = self.latch.display_layer(base);
        }
        self.prev_pressed.clone_from(frame.pressed);
    }

    /// The next time a tap-hold press becomes a hold.
    pub fn next_deadline(&self) -> Option<f64> {
        self.queue.next_deadline()
    }

    /// Call at [`Self::next_deadline`].
    pub fn expire<H: AnalyticsHooks<Prepared = P>>(&mut self, now_ms: f64, hooks: &mut H) {
        self.queue.expire(now_ms, hooks);
    }

    /// Forgets the held keys, on record toggle, device change or keymap
    /// reload: queued events are emitted (pending presses as holds) with
    /// what was decided at their press, and unreleased presses report no
    /// duration.
    pub fn reset<H: AnalyticsHooks<Prepared = P>>(&mut self, hooks: &mut H) {
        self.queue.drain_all(hooks);
        self.prev_pressed.clear();
        self.latch.clear();
        self.duration.reset();
    }

    /// Drops everything without emitting, on teardown.
    pub fn dispose(&mut self) {
        self.queue.dispose();
        self.duration.reset();
        self.latch.clear();
    }
}
