// SPDX-License-Identifier: GPL-2.0-or-later
//! The unlock sequence, the one queue of the writes waiting for it, and the
//! locks: by hand and after a time without edits.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use pipette_js_json::Value;
use pipette_layout::KeyboardLayout;
use pipette_vial::{UNLOCK_POLL_INTERVAL, UnlockStep, UnlockTracker};

use super::{Core, EditError, EditResult};
use crate::auto_lock::AutoLockInputs;
use crate::snapshot::{ConnectionError, UnlockPrompt};
use crate::ticket::Reply;

const DEFAULT_AUTO_LOCK_MINUTES: u32 = 10;
/// The wait before a lock that failed is tried again.
const AUTO_LOCK_RETRY_MS: u64 = 5_000;

fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// A write waiting for its turn.
type Job = Box<dyn FnOnce(&mut Core, EditResult) + Send>;
/// What a queued write needs of the keyboard at its turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Needs {
    /// It sends nothing to the keyboard, and runs whatever the lock is.
    Nothing,
    /// The keyboard must be taking commands: not in a sequence.
    Send,
    /// A locked keyboard would refuse it.
    Unlock,
}

impl Needs {
    pub(crate) fn unlock_if(locked_would_refuse: bool) -> Self {
        if locked_would_refuse { Self::Unlock } else { Self::Send }
    }
}

/// Asked when the write's turn comes, of the keyboard as it is then.
type NeedsAt = Box<dyn Fn(&Core) -> Needs + Send>;

struct Pending {
    needs: NeedsAt,
    macro_warning: bool,
    /// True once its caller has given up.
    stop: Option<Arc<AtomicBool>>,
    job: Job,
}

impl Pending {
    fn given_up(&self) -> bool {
        self.stop.as_ref().is_some_and(|stop| stop.load(Ordering::SeqCst))
    }
}

struct Prompt {
    keys: Vec<(u8, u8)>,
    layout: Option<Arc<KeyboardLayout>>,
    macro_warning: bool,
    /// The keyboard is being connected and is read once it is unlocked.
    connecting: bool,
    tracker: UnlockTracker,
    next_poll: u64,
}

#[derive(Default)]
pub(crate) struct UnlockState {
    prompt: Option<Prompt>,
    /// What the open prompt shows; `None` without one.
    view: Option<Arc<UnlockPrompt>>,
    /// The keyboard was told to start a sequence and has not unlocked: it
    /// ignores every other command until it does, even with the prompt
    /// closed, as nothing cancels a sequence.
    in_sequence: bool,
    /// The writes not yet made, in the order they were asked for.
    waiting: VecDeque<Pending>,
    /// A write of the queue is running.
    draining: bool,
    /// The keyboard the recording gate last asked for.
    gate_uid: Option<String>,
    /// When a prompt was closed because the keyboard said nothing: the gate
    /// asks again once it answers.
    closed_unanswered: Option<u64>,
}

impl UnlockState {
    pub(crate) fn prompting(&self) -> bool {
        self.prompt.is_some()
    }

    pub(crate) fn next_poll(&self) -> Option<u64> {
        self.prompt.as_ref().map(|p| p.next_poll)
    }

    pub(crate) fn view(&self) -> Option<Arc<UnlockPrompt>> {
        self.view.clone()
    }

    /// Takes the queue up again after a write of it panicked.
    pub(crate) fn recover(&mut self) {
        self.draining = false;
    }
}

/// What asking for a prompt came to.
enum Opened {
    Prompting,
    /// The keyboard is unlocked already.
    Unlocked,
    Failed(EditError),
}

impl Core {
    fn show_prompt(&mut self) {
        self.unlock.view = self.unlock.prompt.as_ref().map(|p| {
            Arc::new(UnlockPrompt {
                layout: p.layout.clone(),
                keys: p.keys.clone(),
                macro_warning: p.macro_warning,
                progress: p.tracker.progress(),
                total: p.tracker.total(),
            })
        });
        self.dirty = true;
    }

    fn start_prompt(&mut self, keys: Vec<(u8, u8)>, layout: Option<Arc<KeyboardLayout>>) -> &mut Prompt {
        let next_poll = self.mono() + millis(UNLOCK_POLL_INTERVAL);
        self.unlock.in_sequence = true;
        self.unlock.prompt.insert(Prompt {
            keys,
            layout,
            macro_warning: false,
            connecting: false,
            tracker: UnlockTracker::default(),
            next_poll,
        })
    }

    /// The prompt of a keyboard found in a sequence while connecting it.
    pub(crate) fn prompt_to_connect(&mut self, keys: Vec<(u8, u8)>, layout: Option<Arc<KeyboardLayout>>) {
        self.start_prompt(keys, layout).connecting = true;
        self.show_prompt();
    }

    /// Starts the unlock sequence of the connected keyboard, or keeps the one
    /// under way. The status is read first: a sequence started on an unlocked
    /// keyboard would only have to be finished again.
    fn open_prompt(&mut self, macro_warning: bool) -> Opened {
        if let Some(prompt) = &mut self.unlock.prompt {
            prompt.macro_warning |= macro_warning;
            self.show_prompt();
            return Opened::Prompting;
        }
        let status = match self.protocol.get_unlock_status() {
            Ok(status) => status,
            Err(err) => {
                log::warn!("The unlock status could not be read: {err}");
                return Opened::Failed(EditError::UnlockStatusUnknown);
            }
        };
        if status.unlocked && !status.in_progress {
            self.unlock.in_sequence = false;
            // Nothing that waited goes to a keyboard not compared.
            if self.reopened && !self.compare_reopened() {
                self.reopen_later();
                return Opened::Failed(EditError::ConnectionChanged);
            }
        }
        let Some(keyboard) = self.keyboard_mut() else { return Opened::Failed(EditError::NotConnected) };
        keyboard.unlock_keys = status.keys.clone();
        if status.unlocked && !status.in_progress {
            keyboard.data.unlocked = Some(true);
            return Opened::Unlocked;
        }
        keyboard.data.unlocked = Some(status.unlocked);
        let layout = Some(Arc::clone(&keyboard.layout));
        if !status.in_progress
            && let Err(err) = self.protocol.unlock_start()
        {
            log::warn!("The unlock could not be started: {err}");
            return Opened::Failed(EditError::device(err));
        }
        self.start_prompt(status.keys, layout).macro_warning = macro_warning;
        self.show_prompt();
        Opened::Prompting
    }

    /// The Unlock button, and views that need an unlocked keyboard.
    pub(crate) fn request_unlock(&mut self, macro_warning: bool) {
        if !self.live() || self.keyboard.as_ref().is_none_or(|k| k.unlocked()) {
            return;
        }
        match self.open_prompt(macro_warning) {
            Opened::Prompting => {}
            Opened::Unlocked => self.run_waiting(),
            Opened::Failed(error) => self.abandon(&error),
        }
    }

    /// Closes the prompt without an unlock, for a caller that stopped
    /// waiting. What waited fails, and a tester or typing test that waited is
    /// not entered later; the next write opens the prompt again. The prompt
    /// of a connect ends only by disconnecting.
    pub(crate) fn cancel_unlock(&mut self) {
        if self.unlock.prompt.as_ref().is_some_and(|p| p.connecting) {
            return;
        }
        self.drop_pending_modes();
        self.close_prompt();
        self.abandon(&EditError::UnlockCancelled);
    }

    /// Puts a job at the end of the queue.
    pub(crate) fn wait_in_turn(&mut self, job: impl FnOnce(&mut Core, EditResult) + Send + 'static) {
        self.enqueue(|_| Needs::Nothing, false, job);
    }

    /// Puts a job at the end of the queue and runs what can run.
    pub(crate) fn enqueue(
        &mut self,
        needs: impl Fn(&Core) -> Needs + Send + 'static,
        macro_warning: bool,
        job: impl FnOnce(&mut Core, EditResult) + Send + 'static,
    ) {
        if macro_warning && let Some(prompt) = &mut self.unlock.prompt {
            prompt.macro_warning = true;
            self.show_prompt();
        }
        let needs = Box::new(needs);
        let stop = self.giving_up.clone();
        self.unlock.waiting.push_back(Pending { needs, macro_warning, stop, job: Box::new(job) });
        self.run_waiting();
    }

    /// Runs the queue in order until it is empty or its next write has to
    /// wait for an unlock.
    fn run_waiting(&mut self) {
        if self.unlock.draining {
            return;
        }
        self.unlock.draining = true;
        while !self.unlock.prompting() {
            // A write does not go to a handle already found to refuse, nor to a
            // keyboard whose contents are still to be read.
            if !self.unlock.waiting.is_empty() {
                self.check_handle(1);
                self.settle_contents();
            }
            let Some(front) = self.unlock.waiting.front() else { break };
            let macro_warning = front.macro_warning;
            let locked = self.keyboard.as_ref().is_none_or(|k| !k.unlocked());
            let needs = if front.given_up() { Needs::Nothing } else { (front.needs)(self) };
            let blocked = match needs {
                Needs::Nothing => false,
                Needs::Send => self.unlock.in_sequence,
                Needs::Unlock => self.unlock.in_sequence || locked,
            };
            if blocked && !self.shared.aborting() {
                match self.open_prompt(macro_warning) {
                    Opened::Prompting => break,
                    Opened::Unlocked => continue,
                    Opened::Failed(error) => {
                        self.abandon(&error);
                        break;
                    }
                }
            }
            let Some(next) = self.unlock.waiting.pop_front() else { break };
            // Nothing is sent once a disconnect or a quit is on its way.
            let gate = if self.shared.aborting() {
                Err(EditError::NotConnected)
            } else if next.given_up() {
                Err(EditError::Stopped)
            } else {
                Ok(())
            };
            (next.job)(self, gate);
        }
        self.unlock.draining = false;
    }

    /// Reads whether the keyboard is locked: one that started again since it
    /// was read is. `false` when it does not tell; it then counts as locked.
    /// An open prompt tells by its polls.
    pub(super) fn read_lock_state(&mut self) -> bool {
        if self.unlock.prompting() {
            return true;
        }
        let status = self.once.get_unlock_status().ok();
        if let Some(status) = &status {
            self.unlock.in_sequence = status.in_progress;
        }
        if let Some(keyboard) = self.keyboard_mut() {
            keyboard.data.unlocked = status.as_ref().map(|s| s.unlocked);
            self.dirty = true;
        }
        status.is_some()
    }

    /// Whether the keyboard was told to start a sequence and has not
    /// unlocked.
    pub(super) fn in_sequence(&self) -> bool {
        self.unlock.in_sequence
    }

    fn close_prompt(&mut self) {
        self.unlock.prompt = None;
        self.unlock.view = None;
        self.dirty = true;
    }

    /// Forgets the sequence and fails what waited, when the keyboard is left.
    pub(crate) fn drop_unlock(&mut self) {
        self.close_prompt();
        self.unlock.gate_uid = None;
        self.unlock.closed_unanswered = None;
        self.unlock.in_sequence = false;
        self.abandon(&EditError::UnlockCancelled);
    }

    /// Fails everything that waited, without sending any of it.
    pub(super) fn abandon(&mut self, error: &EditError) {
        for pending in std::mem::take(&mut self.unlock.waiting) {
            let error = error.clone();
            self.step(move |core| (pending.job)(core, Err(error)));
        }
    }

    /// One poll of the sequence.
    pub(crate) fn poll_unlock(&mut self) {
        let later = self.mono() + millis(UNLOCK_POLL_INTERVAL);
        if let Some(prompt) = &mut self.unlock.prompt {
            // A poll that panicked must not stay due.
            prompt.next_poll = later;
        }
        let response = self.once.unlock_poll();
        // The sequence is over only when the keyboard has also left it.
        let in_progress = response.as_ref().is_ok_and(|r| r[1] != 0);
        // The wait counts from the end of the poll: a poll sent too soon
        // restarts the keyboard's countdown.
        let next_poll = self.mono() + millis(UNLOCK_POLL_INTERVAL);
        let Some(prompt) = &mut self.unlock.prompt else { return };
        let connecting = prompt.connecting;
        let step = match prompt.tracker.record(response) {
            UnlockStep::Unlocked if in_progress => UnlockStep::Waiting,
            step => step,
        };
        match step {
            UnlockStep::Waiting => {
                prompt.next_poll = next_poll;
                self.show_prompt();
            }
            UnlockStep::Unlocked => {
                self.unlock.in_sequence = false;
                self.close_prompt();
                if let Some(keyboard) = self.keyboard_mut() {
                    keyboard.data.unlocked = Some(true);
                }
                if connecting {
                    self.load_connected();
                } else {
                    // Nothing that waited goes to a keyboard not compared.
                    if self.reopened && !self.compare_reopened() {
                        self.abandon(&EditError::ConnectionChanged);
                        self.reopen_later();
                    }
                    self.run_waiting();
                }
            }
            // No answer for a while: a connect under way fails, and an open
            // keyboard's prompt is closed (`UnlockDialog.tsx`), which fails
            // what waited for it.
            UnlockStep::Disconnected if connecting => {
                self.close_prompt();
                self.connect_failed(ConnectionError::DeviceLoadFailed);
            }
            UnlockStep::Disconnected => {
                self.cancel_unlock();
                self.unlock.closed_unanswered = Some(self.mono());
            }
        }
    }

    /// Locks the keyboard. Once it has taken the command it is locked,
    /// whatever can be read afterwards.
    fn lock_now(&mut self) -> EditResult {
        self.send(pipette_vial::Protocol::lock)?;
        if let Some(keyboard) = self.keyboard_mut() {
            keyboard.data.unlocked = Some(false);
        }
        Ok(())
    }

    /// The Lock button. While recording, the gate would ask for the unlock
    /// again at once, so the caller confirms turning recording off first.
    pub(crate) fn lock(&mut self, stop_recording: bool, reply: Reply<EditResult>) {
        if !self.live() {
            reply.send(Err(EditError::NotSupported));
            return;
        }
        if self.record_enabled() {
            if !stop_recording {
                reply.send(Err(EditError::RecordArmed));
                return;
            }
            self.set_setting("typingRecordEnabled", Value::Bool(false));
        }
        // A sequence left without a prompt: the keyboard is locked and would
        // not take the command. With a prompt open the lock waits its turn.
        if self.unlock.in_sequence && !self.unlock.prompting() && self.unlock.waiting.is_empty() {
            reply.send(Ok(()));
            return;
        }
        self.submit_write(move |core, gate| {
            reply.send(gate.and_then(|()| core.lock_now()));
        });
    }

    pub(crate) fn auto_lock_now(&mut self) {
        if let Err(err) = self.lock_now() {
            log::warn!("The keyboard could not be locked: {err}");
            let again = self.mono() + AUTO_LOCK_RETRY_MS;
            self.auto_lock.retry_at(again);
        }
    }

    pub(crate) fn record_enabled(&self) -> bool {
        self.settings().is_some_and(|s| s.prefs.typing_record_enabled)
    }

    pub(crate) fn sync_auto_lock(&mut self) {
        let unlocked = self.live() && self.keyboard.as_ref().is_some_and(|k| k.unlocked());
        let suspended = self.matrix.watched() || self.record_enabled();
        // The app config is a file: it is read only while the timer runs.
        let minutes = (unlocked && !suspended).then(|| match self.deps.app.get("autoLockTime") {
            Some(Value::Number(n)) if n >= 1.0 => n as u32,
            _ => DEFAULT_AUTO_LOCK_MINUTES,
        });
        let inputs = AutoLockInputs {
            unlocked,
            minutes: minutes.unwrap_or(DEFAULT_AUTO_LOCK_MINUTES),
            activity: self.activity,
            suspended,
        };
        let now = self.mono();
        self.auto_lock.update(inputs, now);
    }

    /// Recording a locked keyboard records nothing, so the unlock is asked
    /// for: once each time recording and the lock come to hold together for a
    /// keyboard, and not while its unlock state is unknown.
    pub(crate) fn check_record_gate(&mut self) {
        // A prompt nobody gave up is asked for again.
        let answered = self.shared.last_answer.load(Ordering::SeqCst);
        if self.unlock.closed_unanswered.is_some_and(|closed| answered >= closed) {
            self.unlock.closed_unanswered = None;
            self.unlock.gate_uid = None;
        }
        let locked =
            self.keyboard.as_ref().filter(|k| k.unlock_status_known() && !k.unlocked()).map(|k| k.uid());
        let Some(uid) = locked.filter(|_| self.recording.target().is_some()) else {
            self.unlock.gate_uid = None;
            return;
        };
        if self.unlock.gate_uid.as_deref() != Some(uid.as_str()) {
            self.unlock.gate_uid = Some(uid);
            self.request_unlock(false);
        }
    }
}
