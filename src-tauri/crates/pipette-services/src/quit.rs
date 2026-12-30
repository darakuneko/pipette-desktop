// SPDX-License-Identifier: GPL-2.0-or-later
//! The services' part of the quit: the phases of the sequence (shutdown.rs)
//! over the services' parts, and the write of the pending units that follows
//! them however they ended.
//!
//! A shell keeps what is its own around it: telling exit requests apart,
//! stopping the exit while the sequence runs, its windows and devices, and
//! ending the process once [`Services::quit`] has resolved.

use std::future::Future;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use pipette_sync::triggers::SyncTriggers;
use pipette_sync_pending::PendingStore;
use pipette_sync_runtime::SyncRuntime;
use pipette_typing_analytics::Recorder;

use crate::Services;
use crate::shutdown::{MARKER_TIMEOUT, QuitGuard, QuitOutcome, QuitPhase, run_quit_sequence};

/// Builds with debug assertions: how many milliseconds the stub of the
/// [`DEV_DELAYED_PHASE`] phase takes, to run the quit sequence into its
/// deadline. The other phases take no time.
#[cfg(debug_assertions)]
const DEV_QUIT_DELAY_MS_ENV: &str = "PIPETTE_DEV_QUIT_DELAY_MS";

/// The passwordChange phase, which stops a running sync password change.
const PASSWORD_CHANGE_PHASE: usize = 0;

/// The preSyncFinalizers phase, which writes the typing analytics.
const PRE_SYNC_FINALIZERS_PHASE: usize = 1;

/// The inFlightSync phase, which waits for the sync pass holding the lock.
const IN_FLIGHT_SYNC_PHASE: usize = 2;

/// The flushPending phase, which sends the pending sync units.
const FLUSH_PENDING_PHASE: usize = 3;

/// The phase `PIPETTE_DEV_QUIT_DELAY_MS` delays: flushPending.
const DEV_DELAYED_PHASE: usize = FLUSH_PENDING_PHASE;

/// The phases of the quit sequence, in order. extraFinalizers has nothing to
/// run in this build and only waits for its configured time.
const QUIT_PHASES: [&str; 5] =
    ["passwordChange", "preSyncFinalizers", "inFlightSync", "flushPending", "extraFinalizers"];

impl Services {
    /// The guard of this process's quit: a shell asks it what each exit
    /// request means ([`QuitGuard::on_exit_requested`]), and the services'
    /// background work stops once it has started the quit.
    pub fn quit_guard(&self) -> &Arc<QuitGuard> {
        &self.quit
    }

    /// The services' part of the quit sequence, for the exit request that got
    /// [`ExitDecision::StartSequence`](crate::shutdown::ExitDecision) from
    /// [`Self::quit_guard`]; it is run once. Polling stops and the sync
    /// counts as quitting when this is called; the returned future then runs
    /// the phases for at most `deadline` (the app's is
    /// [`QUIT_DEADLINE`](crate::shutdown::QUIT_DEADLINE)), writes the pending
    /// units whether they completed or not, and marks the guard finished.
    /// It must be polled inside [`ServicesDeps::runtime`](crate::ServicesDeps).
    ///
    /// The phases: passwordChange stops the running password change and
    /// waits for it, the typing analytics are written, then inFlightSync and
    /// flushPending wait for the running pass and flush what is pending, and
    /// extraFinalizers has nothing to run. With nothing to wait for, they are
    /// all skipped.
    pub fn quit(&self, deadline: Duration) -> impl Future<Output = QuitOutcome> + Send + use<> {
        // Already so when the guard started the sequence.
        self.quit.start_if_idle();
        let guard = Arc::clone(&self.quit);
        let data_dir = self.user_data.clone();
        let durations = phase_durations();
        let pending = self.pending.clone();
        let recorder = Arc::clone(&self.recorder);
        let runtime = self.sync_runtime.clone();
        let sync = Arc::clone(&self.triggers);
        let sync_work = sync.begin_quit();
        let work = sync_work
            || runtime.password_change_running()
            || recorder.has_pending_work()
            || dev_quit_delay().is_some();
        async move {
            // With nothing to wait for, the phases are skipped and only the
            // pending units are written.
            let phases = if work { phases(durations, recorder, runtime, sync) } else { Vec::new() };
            let outcome = run(phases, deadline, &data_dir, &guard, pending).await;
            log::info!("[quit] sequence ended: {outcome:?}");
            guard.finish();
            outcome
        }
    }
}

/// The phases of the quit sequence, as [`Services::quit`] describes them.
/// Each phase other than passwordChange then waits for its configured time.
fn phases(
    durations: [Duration; QUIT_PHASES.len()],
    recorder: Arc<Recorder>,
    runtime: SyncRuntime,
    sync: Arc<SyncTriggers>,
) -> Vec<QuitPhase> {
    let mut phases = stub_phases(durations);
    phases[PASSWORD_CHANGE_PHASE] = password_change_phase(runtime, QUIT_PHASES[PASSWORD_CHANGE_PHASE]);
    phases[PRE_SYNC_FINALIZERS_PHASE] = recorder_phase(
        recorder,
        QUIT_PHASES[PRE_SYNC_FINALIZERS_PHASE],
        durations[PRE_SYNC_FINALIZERS_PHASE],
    );
    let for_pass = Arc::clone(&sync);
    phases[IN_FLIGHT_SYNC_PHASE] =
        then_wait(IN_FLIGHT_SYNC_PHASE, durations, async move { for_pass.in_flight_pass_ended().await });
    phases[FLUSH_PENDING_PHASE] =
        then_wait(FLUSH_PENDING_PHASE, durations, async move { sync.flush_pending().await });
    phases
}

/// The `passwordChange` phase: marks the app as quitting, so a running
/// change stops at its next batch with its state kept for the next launch,
/// and waits for it to end. Ends at once when none runs.
fn password_change_phase(runtime: SyncRuntime, name: &'static str) -> QuitPhase {
    QuitPhase::new(name, async move {
        runtime.set_quitting();
        runtime.password_change_ended().await;
    })
}

/// The `preSyncFinalizers` phase: when anything is buffered, queued or being
/// written, closes every session and writes everything, before the pending
/// sync units are written so the days it announces go with them. The flush
/// is queued on the recorder's chain, so a deadline that drops this phase
/// does not cut it short. `then` is how long the phase waits afterwards.
fn recorder_phase(recorder: Arc<Recorder>, name: &'static str, then: Duration) -> QuitPhase {
    QuitPhase::new(name, async move {
        if recorder.has_pending_work() {
            recorder.flush_before_quit().await;
        }
        tokio::time::sleep(then).await;
    })
}

/// Runs the quit phases within `deadline`, then writes the pending sync
/// units whether the phases completed or not.
async fn run(
    phases: Vec<QuitPhase>,
    deadline: Duration,
    data_dir: &Path,
    guard: &QuitGuard,
    pending: PendingStore,
) -> QuitOutcome {
    let outcome = run_quit_sequence(phases, deadline, data_dir, guard).await;
    persist_after_quit(pending, MARKER_TIMEOUT).await;
    outcome
}

/// Writes the pending state once the quit sequence has ended, however it
/// ended, after its phases and after its deadline alike: a deadline that cut
/// the sequence short cuts the flushPending phase off, and the units the
/// phases before it recorded would otherwise wait for a delayed write the
/// exit never runs. A file system that stalls the write is given up on after
/// `timeout`, so the exit is held up by at most that.
async fn persist_after_quit(store: PendingStore, timeout: Duration) {
    let write = tokio::task::spawn_blocking(move || store.persist_now());
    match tokio::time::timeout(timeout, write).await {
        Ok(Ok(())) => {}
        Ok(Err(err)) => log::error!("[sync-pending] the pending write did not finish: {err}"),
        Err(_) => log::error!("[sync-pending] gave up on the pending write after {}ms", timeout.as_millis()),
    }
}

/// The phase `index` running `run`, then waiting for its duration.
fn then_wait(
    index: usize,
    durations: [Duration; QUIT_PHASES.len()],
    run: impl Future<Output = ()> + Send + 'static,
) -> QuitPhase {
    let then = durations[index];
    QuitPhase::new(QUIT_PHASES[index], async move {
        run.await;
        tokio::time::sleep(then).await;
    })
}

/// The quit phases as stubs that each wait for their duration.
fn stub_phases(durations: [Duration; QUIT_PHASES.len()]) -> Vec<QuitPhase> {
    QUIT_PHASES
        .iter()
        .zip(durations)
        .map(|(&name, duration)| QuitPhase::new(name, async move { tokio::time::sleep(duration).await }))
        .collect()
}

fn phase_durations() -> [Duration; QUIT_PHASES.len()] {
    let mut durations = [Duration::ZERO; QUIT_PHASES.len()];
    if let Some(delay) = dev_quit_delay() {
        durations[DEV_DELAYED_PHASE] = delay;
    }
    durations
}

#[cfg(debug_assertions)]
fn dev_quit_delay() -> Option<Duration> {
    let value = std::env::var_os(DEV_QUIT_DELAY_MS_ENV)?;
    match value.to_string_lossy().trim().parse::<u64>() {
        Ok(ms) => Some(Duration::from_millis(ms)),
        Err(_) => {
            log::warn!("[quit] ignoring {DEV_QUIT_DELAY_MS_ENV}: {value:?} is not a number of milliseconds");
            None
        }
    }
}

#[cfg(not(debug_assertions))]
fn dev_quit_delay() -> Option<Duration> {
    None
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use pipette_sync_pending::Scheduler;
    use tempfile::TempDir;

    use super::*;
    use crate::events::{Event, EventSink};
    use crate::shutdown::{ExitDecision, QUIT_DEADLINE};

    struct NoEvents;

    impl EventSink for NoEvents {
        fn emit(&self, _: Event) {}
    }

    /// Drops every task: the delayed writes never run.
    struct NoWrites;

    impl Scheduler for NoWrites {
        fn schedule(&self, _: Duration, _: Box<dyn FnOnce() + Send>) {}
    }

    #[test]
    fn the_pending_units_are_written_when_the_deadline_cuts_the_sequence_short() {
        let user_data = TempDir::new().unwrap();
        let pending = crate::pending::restore_with(user_data.path(), Arc::new(NoWrites), Arc::new(NoEvents));
        let unit = "keyboards/0xA1/devices/h/days/2026-04-14";
        let phases = vec![
            QuitPhase::new("preSyncFinalizers", {
                let pending = pending.clone();
                async move { pending.notify_change(unit) }
            }),
            QuitPhase::new("inFlightSync", std::future::pending()),
            QuitPhase::new("flushPending", async {}),
        ];
        let outcome = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(
            run(phases, Duration::from_millis(20), user_data.path(), &QuitGuard::default(), pending),
        );
        assert_eq!(outcome, QuitOutcome::DeadlineReached { unfinished: Some("inFlightSync") });
        let written =
            std::fs::read_to_string(user_data.path().join("local").join("sync-pending.json")).unwrap();
        assert!(written.contains(unit), "{written}");
    }

    #[test]
    fn the_stub_phases_wait_one_after_another() {
        let durations = [100, 200, 300, 400, 500].map(Duration::from_millis);
        // A completed sequence only removes the marker, so the directory
        // need not exist.
        let dir = std::env::temp_dir().join(format!("pipette-lifecycle-{}", std::process::id()));
        let guard = QuitGuard::default();
        assert_eq!(guard.on_exit_requested(), ExitDecision::StartSequence);
        let outcome = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .start_paused(true)
            .build()
            .unwrap()
            .block_on(run_quit_sequence(stub_phases(durations), QUIT_DEADLINE, &dir, &guard));
        assert_eq!(outcome, QuitOutcome::Completed { elapsed: Duration::from_millis(1500) });
        assert!(!dir.exists());
    }

    #[test]
    fn the_delay_applies_to_flush_pending() {
        assert_eq!(QUIT_PHASES[DEV_DELAYED_PHASE], "flushPending");
        assert_eq!(QUIT_PHASES[PASSWORD_CHANGE_PHASE], "passwordChange");
    }

    #[tokio::test]
    async fn the_password_change_phase_stops_a_running_change_and_waits_for_it() {
        let runtime = SyncRuntime::new();
        let run = runtime.try_start_password_change().unwrap();
        let watcher = runtime.clone();
        let ender = tokio::spawn(async move {
            watcher.quitting().await;
            drop(run);
        });
        password_change_phase(runtime.clone(), "passwordChange").run.await;
        assert!(runtime.is_quitting() && !runtime.password_change_running());
        ender.await.unwrap();
        // Without a change it ends at once.
        password_change_phase(SyncRuntime::new(), "passwordChange").run.await;
    }
}
