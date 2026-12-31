// SPDX-License-Identifier: GPL-2.0-or-later
//! The one poll of the switch matrix, and what watches it: the matrix
//! tester, a typing test or view, the recorder and the layer indicator
//! (`use-matrix-tester.ts`, `useInputModes.ts` and the snapshot of
//! `use-typing-recording-tray.ts`).

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use pipette_analyze::snapshot::{SnapshotSource, build_keymap_snapshot};
use pipette_js_json::Value;
use pipette_layout::matrix_state::parse_matrix_state;
use pipette_typing_test::host::{AnalyticsKeyboard, Event};
use pipette_typing_test::run_state::Now;

use super::{Core, DEVICE_POLL_INTERVAL_MS};
use crate::keyboard::{Keyboard, Mode};
use crate::recording::{RecordTarget, Taking};
use crate::snapshot::{MatrixSample, MatrixView, TypingMode};
use crate::typing_run::{FrameKeyboard, TypingRun};

/// The wait between two polls, from the end of one.
pub const MATRIX_POLL_INTERVAL_MS: u64 = 20;

const EMPTY_UID: &str = "0x0";

#[derive(Default)]
pub(crate) struct MatrixState {
    view: Arc<MatrixView>,
    /// Asked for while locked: entered once unlocked.
    pending_tester: bool,
    pending_typing: Option<TypingMode>,
    next_poll: Option<u64>,
    /// The run of the typing test view.
    run: Option<TypingRun>,
    /// The keyboard a keymap snapshot was saved for since recording or a
    /// typing mode came on.
    snapshot_uid: Option<String>,
    /// The unanswered requests there had been at the last frame.
    silences_seen: u32,
    /// When a keyboard that says nothing is next asked for its matrix.
    ask_at: u64,
}

impl MatrixState {
    /// The next record is read against a keymap saved anew.
    pub(crate) fn forget_snapshot(&mut self) {
        self.snapshot_uid = None;
    }

    pub(crate) fn next_poll(&self) -> Option<u64> {
        self.next_poll
    }

    pub(crate) fn view(&self) -> Arc<MatrixView> {
        Arc::clone(&self.view)
    }

    pub(crate) fn typing(&self) -> Option<TypingMode> {
        self.view.typing
    }

    /// The tester or a typing mode is on.
    pub(crate) fn watched(&self) -> bool {
        self.view.tester || self.view.typing.is_some()
    }
}

fn frame_keyboard(keyboard: &Keyboard) -> FrameKeyboard<'_> {
    let tapping_term_ms = keyboard.tapping_term_ms();
    FrameKeyboard { keymap: keyboard, keycodes: &keyboard.table, tapping_term_ms }
}

fn keymap_snapshot(keyboard: &Keyboard, now_ms: u64) -> Option<Value> {
    let uid = keyboard.uid();
    let definition = keyboard.data.definition.as_ref().and_then(Value::as_object);
    let source = SnapshotSource {
        uid: &uid,
        product_name: definition.and_then(|d| d.get("name")).and_then(Value::as_str).unwrap_or_default(),
        layers: keyboard.layers() as usize,
        rows: keyboard.rows() as usize,
        cols: keyboard.cols() as usize,
        layout: Some(&keyboard.layout),
        vial_protocol: keyboard.vial_protocol() as i32,
    };
    let keycode_at = |layer: usize, row: usize, col: usize| {
        let byte = |n: usize| u8::try_from(n).ok();
        keyboard.keycode(byte(layer)?, byte(row)?, byte(col)?)
    };
    build_keymap_snapshot(&source, &keyboard.table, keycode_at, now_ms as f64)
}

impl Core {
    fn unlocked(&self) -> bool {
        self.keyboard.as_ref().is_some_and(|k| k.unlocked())
    }

    fn matrix_readable(&self) -> bool {
        self.live() && self.keyboard.as_ref().is_some_and(|k| k.vial_protocol() >= 3.0)
    }

    fn view_mut(&mut self) -> &mut MatrixView {
        self.dirty = true;
        Arc::make_mut(&mut self.matrix.view)
    }

    fn enter_tester(&mut self) {
        self.matrix.pending_tester = false;
        let view = self.view_mut();
        view.tester = true;
        view.typing = None;
        // A key already down does not wait for the next frame.
        view.ever_pressed = view.pressed.clone();
        self.reload_if_released();
    }

    fn leave_tester(&mut self) {
        self.matrix.pending_tester = false;
        if self.matrix.view.tester {
            let view = self.view_mut();
            view.tester = false;
            view.pressed.clear();
            view.ever_pressed.clear();
        }
    }

    pub(crate) fn set_matrix_tester(&mut self, on: bool) {
        if !on {
            self.leave_tester();
        } else if !self.matrix_readable() || self.matrix.view.tester {
        } else if self.unlocked() {
            self.enter_tester();
        } else {
            self.matrix.pending_tester = true;
            self.request_unlock(false);
        }
    }

    fn enter_typing(&mut self, mode: TypingMode) {
        self.matrix.pending_typing = None;
        if mode == TypingMode::Test {
            // What waits to be classified was not typed into the test.
            let now = self.deps.clock.now_ms();
            self.recording.reset(self.deps.recorder.as_ref(), now);
        } else {
            self.end_run();
        }
        let view = self.view_mut();
        view.tester = false;
        view.ever_pressed.clear();
        view.typing = Some(mode);
    }

    /// A typing test or view starting or ending. A locked keyboard is
    /// unlocked first.
    pub(crate) fn set_typing_mode(&mut self, mode: Option<TypingMode>) {
        let Some(mode) = mode else {
            self.matrix.pending_typing = None;
            self.end_run();
            if self.matrix.view.typing.is_some() {
                let view = self.view_mut();
                view.typing = None;
                view.pressed.clear();
                self.reload_if_released();
            }
            return;
        };
        if matches!(self.mode(), None | Some(Mode::Dummy)) {
        } else if !self.live() || self.unlocked() {
            self.enter_typing(mode);
        } else {
            self.matrix.pending_typing = Some(mode);
            self.request_unlock(false);
        }
    }

    /// The moment as the typing test takes it.
    fn now(&self) -> Now {
        let (monotonic, wall) = (self.mono(), self.deps.clock.now_ms());
        Now { monotonic_ms: monotonic as f64, wall_ms: wall as f64 }
    }

    /// Hands the run something that happened and counts its keystrokes.
    fn tell_run(&mut self, run: &TypingRun, event: Event<'_>) {
        let strokes = run.send(event, self.now(), self.deps.recorder.as_ref());
        let now = self.deps.clock.now_ms();
        for _ in 0..strokes {
            self.recording.counter.increment(now);
        }
    }

    /// Takes or drops the run of the typing test view. Until there is one,
    /// nothing of a typing test is recorded.
    pub(crate) fn set_typing_run(&mut self, run: Option<TypingRun>) {
        self.end_run();
        let (Some(run), Some(device), Some(keyboard)) = (run, self.connected_device(), &self.keyboard) else {
            return;
        };
        let target = AnalyticsKeyboard {
            uid: keyboard.uid(),
            vendor_id: device.info.vendor_id,
            product_id: device.info.product_id,
            product_name: device.info.product_name.clone(),
        };
        let keycodes = Arc::new(keyboard.table.clone());
        self.tell_run(&run, Event::Keyboard(Some((target, keycodes))));
        self.matrix.run = Some(run);
        self.dirty = true;
    }

    /// Emits what the run holds and lets it go.
    fn end_run(&mut self) {
        let Some(run) = self.matrix.run.take() else { return };
        self.tell_run(&run, Event::MatrixReset { held: None });
        self.dirty = true;
    }

    /// The presses held were resolved against the keymap before.
    pub(crate) fn keymap_changed(&mut self) {
        let Some(keyboard) = self.keyboard.clone() else { return };
        let frame = frame_keyboard(&keyboard);
        let now = self.deps.clock.now_ms();
        self.recording.reprime(&frame, self.deps.recorder.as_ref(), now);
        if let Some(run) = self.matrix.run.clone() {
            let pressed = self.matrix.view.pressed.clone();
            self.tell_run(&run, Event::MatrixReset { held: Some(frame.poll(&pressed)) });
        }
    }

    /// The run that takes the frames: the one of an open typing test.
    fn test_run(&self) -> Option<&TypingRun> {
        self.matrix.run.as_ref().filter(|_| self.matrix.view.typing == Some(TypingMode::Test))
    }

    /// How long until the next pending tap-hold press becomes a hold.
    pub(crate) fn tap_hold_wait(&self) -> Option<u64> {
        let now = self.deps.clock.now_ms();
        let recorded = self.recording.next_deadline().map(|at| at.saturating_sub(now));
        let test = self.test_run().and_then(|run| run.next_deadline_in(self.mono()));
        [recorded, test].into_iter().flatten().min()
    }

    pub(crate) fn expire_tap_holds(&mut self) {
        let now = self.deps.clock.now_ms();
        self.recording.expire(self.deps.recorder.as_ref(), now);
        if let Some(run) = self.test_run().cloned() {
            self.tell_run(&run, Event::MatrixExpire);
        }
    }

    /// The layer the indicator shows.
    pub(crate) fn active_layer(&self) -> u32 {
        self.test_run().map_or_else(|| self.recording.active_layer(), TypingRun::layer)
    }

    /// Forgets what waited to be entered.
    pub(crate) fn drop_pending_modes(&mut self) {
        self.matrix.pending_tester = false;
        self.matrix.pending_typing = None;
    }

    pub(crate) fn set_base_layer(&mut self, layer: u32) {
        self.recording.set_base_layer(layer);
        self.dirty = true;
    }

    /// Locking ends the tester and the typing modes; unlocking starts the one
    /// that was asked for.
    pub(crate) fn sync_matrix_with_lock(&mut self) {
        if self.keyboard.is_none() {
            return;
        }
        if !self.unlocked() {
            if self.matrix.view.tester {
                self.leave_tester();
            }
            if self.matrix.view.typing.is_some() {
                self.set_typing_mode(None);
            }
            return;
        }
        if self.matrix.pending_tester {
            self.enter_tester();
        }
        if let Some(mode) = self.matrix.pending_typing {
            self.enter_typing(mode);
        }
    }

    pub(crate) fn reset_matrix(&mut self) {
        let run = self.matrix.run.clone();
        self.end_run();
        if let Some(run) = run {
            // What the view types from here is of no keyboard.
            self.tell_run(&run, Event::Keyboard(None));
        }
        self.matrix = MatrixState::default();
        self.dirty = true;
    }

    fn record_target(&self) -> Option<RecordTarget> {
        let keyboard = self.keyboard.as_ref().filter(|_| self.live() && self.record_enabled())?;
        let uid = keyboard.uid();
        // The settings of this keyboard, not of the one before.
        if uid == EMPTY_UID || self.settings().is_none_or(|s| s.uid != uid) {
            return None;
        }
        let device = self.connected_device()?;
        Some(RecordTarget {
            uid,
            vendor_id: device.info.vendor_id,
            product_id: device.info.product_id,
            product_name: device.info.product_name.clone(),
        })
    }

    /// Starts and ends record sessions, and saves the layout and keymap each
    /// one is to be read against.
    pub(crate) fn sync_recording(&mut self) {
        let target = self.record_target();
        let now = self.deps.clock.now_ms();
        self.dirty |= self.recording.set_target(target, self.deps.recorder.as_ref(), now);

        let active = self.recording.target().is_some() || self.matrix.view.typing.is_some();
        let uid = self.keyboard.as_ref().filter(|_| active && self.mode().is_some()).map(|k| k.uid());
        if uid == self.matrix.snapshot_uid {
            return;
        }
        self.matrix.snapshot_uid = uid;
        if self.matrix.snapshot_uid.is_some()
            && let Some(snapshot) = self.keyboard.as_ref().and_then(|k| keymap_snapshot(k, now))
        {
            self.deps.recorder.keymap_snapshot(snapshot);
        }
    }

    pub(crate) fn set_window_hidden(&mut self, hidden: bool) {
        self.window_hidden = hidden;
        self.schedule_matrix_poll();
    }

    /// Polls while anything watches an unlocked keyboard's matrix, or records
    /// it. A window off the screen watches nothing.
    pub(crate) fn schedule_matrix_poll(&mut self) {
        let wanted = self.matrix_readable()
            && self.unlocked()
            && !self.unlock.prompting()
            && (self.matrix.watched() && !self.window_hidden || self.recording.target().is_some());
        if !wanted {
            self.matrix.next_poll = None;
        } else if self.matrix.next_poll.is_none() {
            self.matrix.next_poll = Some(self.mono());
        }
    }

    /// Until the next matrix poll: longer while the keyboard cannot be reached
    /// or says nothing, since each poll then holds the session for its wait.
    fn matrix_poll_wait(&self) -> u64 {
        if self.handle_closed {
            return DEVICE_POLL_INTERVAL_MS;
        }
        match self.shared.silent.load(Ordering::SeqCst) {
            0 => MATRIX_POLL_INTERVAL_MS,
            silent => (MATRIX_POLL_INTERVAL_MS << silent.min(7)).min(2 * DEVICE_POLL_INTERVAL_MS),
        }
    }

    pub(crate) fn poll_matrix(&mut self) {
        // Set before the request too: a poll that panicked would otherwise
        // stay due and run again at once, for ever.
        self.matrix.next_poll = Some(self.mono() + MATRIX_POLL_INTERVAL_MS);
        // A keyboard that says nothing is asked only now and then; its answer
        // is looked for at every frame, and polling goes on as soon as it is
        // there.
        if self.shared.silent.load(Ordering::SeqCst) > 0 && !self.handle_closed {
            if self.deps.device.caught_up() {
                self.shared.silent.store(0, Ordering::SeqCst);
            } else if self.mono() < self.matrix.ask_at {
                return;
            }
        }
        let response = self.once.get_matrix_state();
        let wait = self.matrix_poll_wait();
        let looking = self.shared.silent.load(Ordering::SeqCst) > 0 && !self.handle_closed;
        self.matrix.ask_at = self.mono() + wait;
        self.matrix.next_poll = Some(self.mono() + if looking { MATRIX_POLL_INTERVAL_MS } else { wait });
        // A keyboard that has gone is found by the connection check.
        let Ok(data) = response else { return };
        let Some(keyboard) = self.keyboard.clone() else { return };
        let pressed: BTreeSet<(u32, u32)> = parse_matrix_state(&data, keyboard.rows(), keyboard.cols())
            .into_iter()
            .map(|p| (p.row, p.col))
            .collect();
        let now = self.deps.clock.now_ms();
        self.shared.matrix_frame(&MatrixSample {
            at_ms: now,
            generation: self.generation,
            pressed: Arc::new(pressed.clone()),
        });

        if self.matrix.watched() && self.matrix.view.pressed != pressed {
            let view = self.view_mut();
            view.pressed.clone_from(&pressed);
            if view.tester {
                view.ever_pressed.extend(pressed.iter().copied());
            }
        }
        let silences = self.shared.silences.load(Ordering::SeqCst);
        let was_silent = std::mem::replace(&mut self.matrix.silences_seen, silences) != silences;
        // The tester's key presses are not typing.
        if self.matrix.view.tester {
            return;
        }
        let layer = self.active_layer();
        let frame = frame_keyboard(&keyboard);
        if was_silent {
            // Keys down now went down while the keyboard said nothing.
            self.recording.rebase(&pressed, &frame, self.deps.recorder.as_ref(), now);
        }
        let taking = match self.matrix.view.typing {
            // A test's keys are recorded by its run, if the view has given it.
            Some(TypingMode::Test) => Taking::Note,
            Some(TypingMode::View) => Taking::View,
            // Outside a typing mode nothing shows the layer indicator.
            None => Taking::Ambient,
        };
        self.recording.frame(&pressed, &frame, taking, self.deps.recorder.as_ref(), now);
        if let Some(run) = self.test_run().cloned() {
            self.tell_run(&run, Event::Matrix(frame.poll(&pressed)));
        }
        self.dirty |= layer != self.active_layer();
    }
}
