// SPDX-License-Identifier: GPL-2.0-or-later
//! The layer hover preview (`use-layer-hover-preview.ts`): dwelling on a layer
//! key, on an encoder direction with a layer keycode or on a layer number
//! draws the keyboard with that layer, without switching to it. The hovered
//! key keeps its own legend, so that the pointer can stay on it. With auto
//! switch, a preview that stays switches to the layer.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{Context, Task, Window};
use pipette_keycodes::get_layer_op_target;
use pipette_session::Keyboard;

use super::KeymapPane;
use crate::keyboard::Slot;
use crate::state::{app_state, session_slot};

/// The dwell for a keyboard without settings.
const DEFAULT_DELAY: Duration = Duration::from_millis(300);

/// What the pointer is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Source {
    Key(Slot),
    /// A layer's number in the layer list.
    Panel(u8),
}

/// The settings of the preview.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Timing {
    enabled: bool,
    delay: Duration,
    switch_after: Option<Duration>,
}

/// A preview and what it was started under: it is shown only while these are
/// still so.
#[derive(Clone)]
pub(super) struct Target {
    pub(super) layer: u8,
    source: Source,
    generation: u64,
    under: u8,
    keyboard: Arc<Keyboard>,
    serial: u64,
}

impl Target {
    /// The key that keeps the legend of the layer shown before.
    pub(super) fn kept(&self) -> Option<(Slot, u8)> {
        match self.source {
            Source::Key(slot) => Some((slot, self.under)),
            Source::Panel(_) => None,
        }
    }
}

#[derive(Default)]
pub(super) struct Preview {
    shown: Option<Target>,
    pending: Option<Task<()>>,
    switching: Option<(Duration, Task<()>)>,
    /// A panel preview has shown, so the next number shows without a dwell.
    swept: bool,
    serial: u64,
}

impl KeymapPane {
    fn preview_timing(cx: &Context<Self>) -> Timing {
        let settings = app_state(cx).editor.read(cx).settings(cx);
        let millis = |value: f64| Duration::from_millis(value as u64);
        settings.map_or(Timing { enabled: true, delay: DEFAULT_DELAY, switch_after: None }, |settings| {
            let prefs = &settings.prefs;
            Timing {
                enabled: prefs.layer_hover_preview,
                delay: millis(prefs.layer_hover_preview_delay_ms),
                switch_after: prefs.layer_hover_auto_switch.then(|| millis(prefs.layer_hover_auto_switch_ms)),
            }
        })
    }

    /// Whether no preview may start or stay.
    fn preview_blocked(&self, cx: &Context<Self>) -> bool {
        let editor = app_state(cx).editor.read(cx);
        !Self::preview_timing(cx).enabled
            || editor.popover().is_some()
            || editor.has_picked()
            || editor.multi().next().is_some()
            || self.board.read(cx).dragging().is_some()
            || self.view_matrix.is_some()
            || editor.pack_read_only()
    }

    fn still_so(target: &Target, cx: &Context<Self>) -> bool {
        let state = app_state(cx);
        let snapshot = state.session.read(cx).snapshot();
        snapshot.generation == target.generation
            && state.editor.read(cx).layer() == target.under
            && snapshot.keyboard.as_ref().is_some_and(|keyboard| Arc::ptr_eq(keyboard, &target.keyboard))
    }

    /// The preview on screen.
    pub(super) fn preview(&self) -> Option<&Target> {
        self.preview.shown.as_ref()
    }

    /// What previewing from `source` would show; `None` for anything that is
    /// not another layer of this keyboard.
    fn target_of(source: Source, cx: &Context<Self>) -> Option<Target> {
        let state = app_state(cx);
        let snapshot = state.session.read(cx).snapshot();
        let keyboard = snapshot.keyboard.as_ref()?;
        let under = state.editor.read(cx).layer();
        let layer = match source {
            Source::Panel(layer) => layer,
            Source::Key(slot) => {
                let code = keyboard.keycode_of(under, session_slot(slot)?)?;
                let target = get_layer_op_target(&keyboard.table.serialize(code))?;
                u8::try_from(target.layer).ok()?
            }
        };
        (u32::from(layer) < keyboard.layers() && layer != under).then(|| Target {
            layer,
            source,
            generation: snapshot.generation,
            under,
            keyboard: Arc::clone(keyboard),
            serial: 0,
        })
    }

    /// The pointer came onto `source`: its preview shows after the dwell, or
    /// at once while the layer numbers are being swept.
    pub(super) fn hover(&mut self, source: Source, window: &mut Window, cx: &mut Context<Self>) {
        // The preview on screen stays while this one waits, but no longer
        // switches.
        self.preview.switching = None;
        let panel = matches!(source, Source::Panel(_));
        let swept = panel && self.preview.swept;
        if !panel {
            self.preview.swept = false;
        }
        let target = if self.preview_blocked(cx) { None } else { Self::target_of(source, cx) };
        let Some(mut target) = target else {
            self.hide_preview(window, cx);
            return;
        };
        self.preview.serial += 1;
        target.serial = self.preview.serial;
        if swept {
            self.show_preview(target, window, cx);
            return;
        }
        let delay = Self::preview_timing(cx).delay;
        self.preview.pending = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update_in(cx, |this, window, cx| {
                if !this.preview_blocked(cx) && Self::still_so(&target, cx) {
                    this.show_preview(target, window, cx);
                }
            });
        }));
    }

    fn show_preview(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        self.preview.swept |= matches!(target.source, Source::Panel(_));
        self.preview.pending = None;
        self.preview.shown = Some(target);
        self.arm_switch(window, cx);
        self.follow(window, cx);
    }

    /// Starts the count to the auto switch for the preview on screen.
    fn arm_switch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let after = Self::preview_timing(cx).switch_after;
        let (Some(after), Some(shown)) = (after, self.preview.shown.as_ref()) else {
            self.preview.switching = None;
            return;
        };
        let serial = shown.serial;
        let task = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(after).await;
            let _ = this.update_in(cx, |this, window, cx| {
                let shown = this.preview.shown.as_ref().filter(|shown| shown.serial == serial);
                let Some(layer) = shown.filter(|shown| Self::still_so(shown, cx)).map(|s| s.layer) else {
                    return;
                };
                if this.preview_blocked(cx) {
                    return;
                }
                // As after a click: the next number waits for a dwell.
                this.end_preview(window, cx);
                let editor = app_state(cx).editor.clone();
                editor.update(cx, |editor, cx| editor.set_layer(layer, cx));
            });
        });
        self.preview.switching = Some((after, task));
    }

    /// Takes the preview off the screen and drops a waiting one.
    fn hide_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.preview.pending = None;
        self.preview.switching = None;
        if self.preview.shown.take().is_some() {
            self.follow(window, cx);
        }
    }

    /// The hover is over.
    pub(super) fn end_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.preview.swept = false;
        self.hide_preview(window, cx);
    }

    /// Drops a preview that no longer fits, and restarts the count when the
    /// auto switch setting changed.
    pub(super) fn follow_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shown) = &self.preview.shown else { return };
        if self.preview_blocked(cx) || !Self::still_so(shown, cx) {
            self.preview.swept = false;
            self.preview.pending = None;
            self.preview.switching = None;
            self.preview.shown = None;
            return;
        }
        let armed = self.preview.switching.as_ref().map(|(after, _)| *after);
        // A hover that dropped the count keeps it dropped until it shows.
        if self.preview.pending.is_none() && armed != Self::preview_timing(cx).switch_after {
            self.arm_switch(window, cx);
        }
    }
}
