// SPDX-License-Identifier: GPL-2.0-or-later
//! The heatmap of the view only mode while recording (useTypingHeatmap): the
//! presses of the layer shown over the last minutes, read every few seconds.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{Context, Task};
use pipette_layout::MatrixPos;
use pipette_typing_test::heatmap::{
    HeatmapCells, HeatmapWindow, TYPING_HEATMAP_DEFAULT_WINDOW_MIN, TYPING_HEATMAP_POLL_MS,
};

use super::screen::TypingScreen;
use crate::keyboard::{Heatmap, HeatmapCell};

pub(super) struct Heat {
    window_min: u32,
    /// The layer being read, with the task that reads it.
    reading: Option<(u32, Task<()>)>,
    shown: Option<Arc<Heatmap>>,
}

impl Default for Heat {
    fn default() -> Self {
        Self { window_min: TYPING_HEATMAP_DEFAULT_WINDOW_MIN as u32, reading: None, shown: None }
    }
}

impl Heat {
    /// The colours of the keys, `None` before any press was read.
    pub fn shown(&self) -> Option<&Arc<Heatmap>> {
        self.shown.as_ref()
    }

    pub fn window_min(&self) -> u32 {
        self.window_min
    }

    /// Ends the reading.
    pub fn stop(&mut self) {
        self.reading = None;
    }
}

/// The faded counts as the keyboard draws them.
fn heatmap(cells: &HeatmapCells, window: &HeatmapWindow) -> Option<Arc<Heatmap>> {
    let peak = window.peak();
    if peak.total <= 0. {
        return None;
    }
    let cells: HashMap<MatrixPos, HeatmapCell> = cells
        .iter()
        .filter_map(|(key, cell)| {
            let (row, col) = key.split_once(',')?;
            let pos = MatrixPos::new(row.parse().ok()?, col.parse().ok()?);
            Some((pos, HeatmapCell { total: cell.total, tap: cell.tap, hold: cell.hold }))
        })
        .collect();
    Some(Arc::new(Heatmap { cells, max_total: peak.total, max_tap: peak.tap, max_hold: peak.hold }))
}

impl TypingScreen {
    /// The minutes the heatmap covers (the application's setting).
    pub fn set_heatmap_window(&mut self, minutes: u32, cx: &mut Context<Self>) {
        if self.heat.window_min != minutes {
            self.heat.window_min = minutes;
            self.heat.reading = None;
            self.heat.shown = None;
            self.sync_heat(cx);
            self.mark_board(cx);
            cx.notify();
        }
    }

    /// Reads the presses while the view only mode records, of the layer the
    /// keyboard shows; else stops and drops them.
    pub(super) fn sync_heat(&mut self, cx: &mut Context<Self>) {
        let wanted =
            (self.options.host.view_only && self.options.host.recording_active).then_some(self.board_layer);
        if wanted == self.heat.reading.as_ref().map(|(layer, _)| *layer) {
            return;
        }
        self.heat.shown = None;
        self.heat.reading = wanted.map(|layer| (layer, self.read_heat(layer, cx)));
        self.mark_board(cx);
        cx.notify();
    }

    fn read_heat(&self, layer: u32, cx: &mut Context<Self>) -> Task<()> {
        let window_ms = f64::from(self.heat.window_min) * 60_000.;
        cx.spawn(async move |this, cx| {
            let mut window = HeatmapWindow::new(window_ms);
            let mut started = false;
            loop {
                // Nothing is read for a window off the screen.
                let Ok(hidden) = this.update(cx, |_, cx| crate::state::is_hidden(cx)) else { break };
                if hidden {
                    cx.background_executor()
                        .timer(Duration::from_millis(TYPING_HEATMAP_POLL_MS as u64))
                        .await;
                    continue;
                }
                let Ok((answer, now)) = this.update(cx, |this, _| {
                    let now = this.clock.now_ms() as f64;
                    let uid = this.keeper.uid.clone();
                    (this.services.matrix_heatmap(uid, layer, now - window_ms), now)
                }) else {
                    break;
                };
                // A failed read is tried again with the next.
                if let Ok(heat) = answer.await {
                    let cells = if started { window.poll(&heat, now) } else { window.start(&heat, now) };
                    started = true;
                    let shown = heatmap(&cells, &window);
                    let updated = this.update(cx, |this, cx| {
                        // Most reads find what is shown already.
                        if this.heat.shown != shown {
                            this.heat.shown = shown;
                            this.mark_board(cx);
                            cx.notify();
                        }
                    });
                    if updated.is_err() {
                        break;
                    }
                }
                cx.background_executor().timer(Duration::from_millis(TYPING_HEATMAP_POLL_MS as u64)).await;
            }
        })
    }

    /// Colours the keyboard with what was read.
    pub(super) fn mark_board(&mut self, cx: &mut Context<Self>) {
        let Some(props) = &self.board_props else { return };
        let mut marks = props.marks.clone();
        if let Some(heatmap) = self.heat.shown() {
            marks.heatmap = Some(Arc::clone(heatmap));
        }
        self.board.update(cx, |board, cx| board.set_marks(marks, cx));
    }
}
