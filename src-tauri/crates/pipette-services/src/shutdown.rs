// SPDX-License-Identifier: GPL-2.0-or-later
//! The quit sequence: ordered asynchronous phases that run before the app
//! exits, bounded by one overall deadline (password change → pre-sync
//! finalizers → the running sync pass → the pending flush → the remaining
//! finalizers, 30 s in all).
//!
//! The coordinator here knows nothing of the services or of a shell:
//! quit.rs builds the phases and runs them. The shell turns each exit
//! request into a [`QuitGuard`] decision, calls
//! [`Services::quit`](crate::Services::quit) when the guard says to start,
//! and calls [`record_interruption`] before a second request ends the app
//! while the sequence runs.

use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use pipette_fs::write_file_atomic;
use serde::Serialize;
use tokio::time::Instant;

/// How long the quit sequence may run before the app exits anyway: a
/// stalled request has no timeout of its own and must not keep the app
/// from exiting.
pub const QUIT_DEADLINE: Duration = Duration::from_secs(30);

/// File name of the marker written when the sequence does not finish (the
/// deadline cuts it short, or a second exit request ends the app while it
/// runs), in the userData directory.
pub const PENDING_MARKER_FILE: &str = "quit-pending.json";

/// One step of the quit sequence. The future must not start its work
/// before it is first polled (`tokio::time::sleep` fixes its deadline when
/// created, so it goes inside an `async` block): every phase is built
/// before the first one runs.
pub struct QuitPhase {
    pub name: &'static str,
    pub run: Pin<Box<dyn Future<Output = ()> + Send>>,
}

impl QuitPhase {
    pub fn new(name: &'static str, run: impl Future<Output = ()> + Send + 'static) -> Self {
        Self { name, run: Box::pin(run) }
    }
}

/// How the quit sequence ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuitOutcome {
    Completed {
        elapsed: Duration,
    },
    /// The deadline passed while `unfinished` was running (`None` when it
    /// passed between phases). The phases after it never started.
    DeadlineReached {
        unfinished: Option<&'static str>,
    },
    /// A second exit request ended the app while `unfinished` was running
    /// (`None` when no phase was). The phases after it never start.
    Interrupted {
        unfinished: Option<&'static str>,
    },
}

/// What to do with an exit request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitDecision {
    /// The first request: stop the exit and start the quit sequence.
    StartSequence,
    /// The sequence is running and has not claimed the marker: this request
    /// owns the marker from now on. Record the interruption and let the exit
    /// through without waiting for the sequence.
    ExitNow,
    /// The sequence has claimed the marker, or an earlier request already
    /// owns it: wait for the sequence with [`QuitGuard::wait_until_finished`]
    /// and let the exit through, writing nothing.
    Exit,
}

/// Where the quit sequence is. The marker has exactly one writer per quit:
/// the sequence, once it moves `Running` to `Finalizing`, or the exit
/// request that moves `Running` to `Interrupted`. The two moves start from
/// the same state, so only the first of them happens.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum State {
    #[default]
    Idle,
    /// The phases are running and nobody has claimed the marker.
    Running,
    /// A second exit request owns the marker; the sequence leaves it alone.
    Interrupted,
    /// The sequence owns the marker and is updating it.
    Finalizing,
    /// The sequence has ended.
    Done,
}

#[derive(Debug, Default)]
struct GuardState {
    state: State,
    phase: Option<&'static str>,
}

/// The re-entry guard of the quit sequence. Every exit path (the tray, the last
/// window closing, a signal, the exit the sequence itself requests) asks it
/// what to do: the first request starts the sequence, a request while it runs
/// ends the app at once, and the exit the sequence requests when it ends goes
/// through.
///
/// It also decides who writes the pending marker (see [`State`]) and tracks
/// the phase [`run_quit_sequence`] is running, for the marker an early exit
/// writes.
#[derive(Debug, Default)]
pub struct QuitGuard {
    inner: Mutex<GuardState>,
    finished: Condvar,
}

impl QuitGuard {
    fn lock(&self) -> MutexGuard<'_, GuardState> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn on_exit_requested(&self) -> ExitDecision {
        let mut inner = self.lock();
        match inner.state {
            State::Idle => {
                inner.state = State::Running;
                ExitDecision::StartSequence
            }
            State::Running => {
                inner.state = State::Interrupted;
                ExitDecision::ExitNow
            }
            State::Interrupted | State::Finalizing | State::Done => ExitDecision::Exit,
        }
    }

    /// The first request's [`ExitDecision::StartSequence`] for a caller that
    /// must never interrupt or follow a quit already under way (the update
    /// of the shell): `true` when the guard was idle and is now
    /// running the sequence, `false`, changing nothing, otherwise.
    pub fn start_if_idle(&self) -> bool {
        let mut inner = self.lock();
        if inner.state == State::Idle {
            inner.state = State::Running;
            true
        } else {
            false
        }
    }

    /// Claims the marker for the sequence's own update. `false` when a second
    /// exit request already owns it: the sequence then neither writes nor
    /// removes the marker.
    fn claim_marker(&self) -> bool {
        let mut inner = self.lock();
        if inner.state == State::Running {
            inner.state = State::Finalizing;
            true
        } else {
            false
        }
    }

    /// Marks the sequence as ended, so the next exit request goes through,
    /// and wakes the requests waiting in [`Self::wait_until_finished`].
    pub fn finish(&self) {
        self.lock().state = State::Done;
        self.finished.notify_all();
    }

    /// Waits until the sequence has ended or `timeout` has passed. An exit
    /// request that arrives while the sequence updates the marker waits here,
    /// so the exit does not cut that update short.
    pub fn wait_until_finished(&self, timeout: Duration) {
        let inner = self.lock();
        let _ = self
            .finished
            .wait_timeout_while(inner, timeout, |inner| inner.state == State::Finalizing)
            .unwrap_or_else(PoisonError::into_inner);
    }

    /// The phase running now. A phase the deadline cut off stays recorded.
    pub fn running_phase(&self) -> Option<&'static str> {
        self.lock().phase
    }

    fn set_running_phase(&self, phase: Option<&'static str>) {
        self.lock().phase = phase;
    }

    /// Whether an exit has been requested. A window closed while quitting
    /// closes instead of hiding in the tray.
    pub fn is_quitting(&self) -> bool {
        self.lock().state != State::Idle
    }
}

/// Runs the phases one after another until they all end or `deadline`
/// passes, logging each phase's start and duration and recording the running
/// one in `guard`. A phase cut off by the deadline is dropped mid-await, so a
/// phase must leave nothing half-written at an await point.
async fn run_phases(phases: Vec<QuitPhase>, deadline: Duration, guard: &QuitGuard) -> QuitOutcome {
    let started = Instant::now();
    let mut current: Option<&'static str> = None;
    let sequence = async {
        for phase in phases {
            current = Some(phase.name);
            guard.set_running_phase(current);
            let phase_started = Instant::now();
            log::info!("[quit] +{}ms phase {} started", started.elapsed().as_millis(), phase.name);
            phase.run.await;
            log::info!(
                "[quit] +{}ms phase {} finished in {}ms",
                started.elapsed().as_millis(),
                phase.name,
                phase_started.elapsed().as_millis()
            );
            current = None;
            guard.set_running_phase(None);
        }
    };
    let result = tokio::time::timeout(deadline, sequence).await;
    match result {
        Ok(()) => QuitOutcome::Completed { elapsed: started.elapsed() },
        Err(_) => {
            log::warn!(
                "[quit] +{}ms deadline of {}ms reached during {}",
                started.elapsed().as_millis(),
                deadline.as_millis(),
                current.unwrap_or("(between phases)")
            );
            QuitOutcome::DeadlineReached { unfinished: current }
        }
    }
}

/// How long a marker update may take. The update syncs a file to disk, which
/// a stalled file system can hold up forever, so it runs on a blocking thread
/// and the exit goes ahead when this passes. The whole sequence therefore
/// ends within the phase deadline plus this, and an exit that interrupts it
/// is held up by at most this.
pub const MARKER_TIMEOUT: Duration = Duration::from_secs(3);

/// Writes or removes the pending marker for an outcome: the file path, the
/// outcome and the phase deadline.
type MarkerUpdate = fn(&Path, &QuitOutcome, Duration) -> std::io::Result<()>;

/// Runs the phases, then records what is left for the next launch: the
/// marker in `data_dir` is written when the deadline cut the sequence short
/// and removed when every phase ended. When a second exit request has
/// claimed the marker in `guard` the sequence leaves it as that request
/// wrote it. The sequence's
/// outcome is returned whether the marker update succeeded, failed or ran
/// past [`MARKER_TIMEOUT`].
pub async fn run_quit_sequence(
    phases: Vec<QuitPhase>,
    deadline: Duration,
    data_dir: &Path,
    guard: &QuitGuard,
) -> QuitOutcome {
    run_quit_sequence_with(phases, deadline, data_dir, guard, update_marker, MARKER_TIMEOUT).await
}

async fn run_quit_sequence_with(
    phases: Vec<QuitPhase>,
    deadline: Duration,
    data_dir: &Path,
    guard: &QuitGuard,
    update: MarkerUpdate,
    marker_timeout: Duration,
) -> QuitOutcome {
    let outcome = run_phases(phases, deadline, guard).await;
    if !guard.claim_marker() {
        log::info!("[quit] the marker belongs to the exit request that interrupted the sequence");
        return outcome;
    }
    update_marker_bounded(data_dir, &outcome, deadline, update, marker_timeout).await;
    outcome
}

/// Writes the marker for a sequence that a second exit request ends while
/// `unfinished` runs, before the app exits. Only the request that got
/// [`ExitDecision::ExitNow`] calls this: that decision hands it the marker,
/// and the sequence no longer touches it. Returns within [`MARKER_TIMEOUT`]
/// whether the write succeeded, failed or stalled.
///
/// A request that lands after the last phase ended but before the sequence
/// claims the marker writes it too; it only makes the next launch look at
/// work that is already done.
pub async fn record_interruption(unfinished: Option<&'static str>, deadline: Duration, data_dir: &Path) {
    record_interruption_with(unfinished, deadline, data_dir, update_marker, MARKER_TIMEOUT).await;
}

async fn record_interruption_with(
    unfinished: Option<&'static str>,
    deadline: Duration,
    data_dir: &Path,
    update: MarkerUpdate,
    marker_timeout: Duration,
) {
    let outcome = QuitOutcome::Interrupted { unfinished };
    update_marker_bounded(data_dir, &outcome, deadline, update, marker_timeout).await;
}

/// Runs `update` for the marker in `data_dir` on a blocking thread, giving up
/// after `marker_timeout`; failures are logged.
async fn update_marker_bounded(
    data_dir: &Path,
    outcome: &QuitOutcome,
    deadline: Duration,
    update: MarkerUpdate,
    marker_timeout: Duration,
) {
    let marker = data_dir.join(PENDING_MARKER_FILE);
    let task = {
        let (marker, outcome) = (marker.clone(), outcome.clone());
        tokio::task::spawn_blocking(move || update(&marker, &outcome, deadline))
    };
    // On a timeout the blocking thread is left running; it cannot be
    // cancelled, and the process exit ends it.
    match tokio::time::timeout(marker_timeout, task).await {
        Ok(Ok(Ok(()))) => {}
        Ok(Ok(Err(err))) => log::error!("[quit] failed to update {}: {err}", marker.display()),
        Ok(Err(err)) => log::error!("[quit] the update of {} did not finish: {err}", marker.display()),
        Err(_) => log::error!(
            "[quit] gave up on updating {} after {}ms",
            marker.display(),
            marker_timeout.as_millis()
        ),
    }
}

fn update_marker(marker: &Path, outcome: &QuitOutcome, deadline: Duration) -> std::io::Result<()> {
    match outcome {
        QuitOutcome::Completed { .. } => remove_marker(marker),
        QuitOutcome::DeadlineReached { unfinished } => write_marker(marker, *unfinished, deadline, false),
        QuitOutcome::Interrupted { unfinished } => write_marker(marker, *unfinished, deadline, true),
    }
}

/// The body of the pending marker:
/// - `unfinishedPhase`: the phase that was running, `null` when none was;
/// - `deadlineMs`: the phase deadline of the sequence;
/// - `interrupted`: present, and `true`, only when a second exit request
///   ended the app before the sequence ended. A marker without it was
///   written at the deadline.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PendingMarker {
    unfinished_phase: Option<&'static str>,
    deadline_ms: u128,
    #[serde(skip_serializing_if = "is_false")]
    interrupted: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn write_marker(
    marker: &Path,
    unfinished: Option<&'static str>,
    deadline: Duration,
    interrupted: bool,
) -> std::io::Result<()> {
    if let Some(dir) = marker.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let body = serde_json::to_vec(&PendingMarker {
        unfinished_phase: unfinished,
        deadline_ms: deadline.as_millis(),
        interrupted,
    })
    .map_err(std::io::Error::other)?;
    write_file_atomic(marker, &body)
}

fn remove_marker(marker: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(marker) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

#[cfg(test)]
mod tests;
