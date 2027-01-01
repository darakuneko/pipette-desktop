// SPDX-License-Identifier: GPL-2.0-or-later
//! Everything behind the screens that knows no window: a Tokio runtime on
//! threads of its own, the services on it and the session on the services.
//!
//! What happens outside the main thread (an event of the services, a change of
//! the app config, a termination signal) arrives as an [`Inbound`].

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use pipette_app_config::{AppConfigStore, Value};
use pipette_hid::HidService;
use pipette_net::{Http, Limits, ReqwestClient};
use pipette_services::events::{Event, EventSink};
use pipette_services::owner::{OtherDirectory, UserDataLock};
use pipette_services::shutdown::{MARKER_TIMEOUT, PENDING_MARKER_FILE, QUIT_DEADLINE, record_interruption};
use pipette_services::{Services, ServicesDeps, e2e_run};
use pipette_session::services_adapter::{Recording, forward_event, session_deps, sync_readiness};
use pipette_session::{SessionHandle, SyncReadiness, TypingRecorder};
use tokio::runtime::Runtime;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::task::JoinHandle;

use super::os::TrayEvent;
use super::pending_writes::PendingWrites;

/// The app's version (package.json).
pub const APP_VERSION: &str = env!("PIPETTE_APP_VERSION");

/// Something from outside the main thread.
#[derive(Debug)]
pub enum Inbound {
    Service(Event),
    /// A key of the app config was stored.
    Config(String, Value),
    /// SIGTERM or SIGINT.
    Quit(&'static str),
    Tray(TrayEvent),
    /// The program was started again while it runs.
    SecondLaunch,
}

/// What the process brings.
pub struct BackendDeps {
    pub user_data: PathBuf,
    /// The process's hold on `user_data`.
    pub lock: UserDataLock,
    pub config: Arc<AppConfigStore>,
    pub hid: Arc<HidService>,
}

#[derive(Debug, thiserror::Error)]
pub enum BackendError {
    #[error("the background threads could not be started: {0}")]
    Runtime(std::io::Error),
    #[error("{0}")]
    Directory(#[from] OtherDirectory),
    #[error("the keyboard session could not be started: {0}")]
    Session(std::io::Error),
}

impl QuitProgress {
    fn enter(&self, step: Option<&'static str>) {
        *self.step.lock().unwrap_or_else(PoisonError::into_inner) = step;
    }

    fn running(&self) -> Option<&'static str> {
        *self.step.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The pending marker of a quit whose `step` did not end by the deadline, in
/// the form the services write theirs.
async fn write_marker(user_data: &Path, step: &'static str, deadline: Duration) {
    let marker = user_data.join(PENDING_MARKER_FILE);
    let body = format!(r#"{{"unfinishedPhase":"{step}","deadlineMs":{}}}"#, deadline.as_millis());
    let write = tokio::task::spawn_blocking(move || pipette_fs::write_file_atomic(&marker, body.as_bytes()));
    match tokio::time::timeout(MARKER_TIMEOUT, write).await {
        Ok(Ok(Ok(()))) => {}
        Ok(Ok(Err(err))) => log::error!("[quit] the pending marker could not be written: {err}"),
        Ok(Err(err)) => log::error!("[quit] the write of the pending marker did not finish: {err}"),
        Err(_) => log::error!("[quit] gave up on writing the pending marker"),
    }
}

struct Sink(UnboundedSender<Inbound>);

impl EventSink for Sink {
    fn emit(&self, event: Event) {
        // The receiver is gone only once the app is ending.
        let _ = self.0.send(Inbound::Service(event));
    }
}

/// The step of the quit that ends the keyboard session, and the one that
/// waits for the typing records, as the pending marker names them.
const SESSION_STEP: &str = "keyboardSession";
const RECORDS_STEP: &str = "typingRecords";
const WRITES_STEP: &str = "fileWrites";

/// The quit as far as this side of the services knows it.
#[derive(Default)]
struct QuitProgress {
    /// The step before the services' quit that is running.
    step: Mutex<Option<&'static str>>,
    /// A second request owns the marker.
    interrupted: AtomicBool,
}

pub struct Backend {
    /// `None` only while dropping.
    runtime: Option<Runtime>,
    pub user_data: PathBuf,
    pub config: Arc<AppConfigStore>,
    pub services: Arc<Services>,
    pub session: SessionHandle,
    recording: Arc<Recording>,
    recorder: Arc<dyn TypingRecorder>,
    pub hid: Arc<HidService>,
    inbound: UnboundedSender<Inbound>,
    quit_deadline: Cell<Duration>,
    /// The next quit sequence panics, for a test.
    quit_fault: Cell<bool>,
    quit_progress: Arc<QuitProgress>,
    writes: PendingWrites,
}

impl Drop for Backend {
    fn drop(&mut self) {
        // What had to be written was waited for by the quit; nothing here
        // may hold up the end of the process.
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

impl Backend {
    /// Builds and starts the services, then the session.
    pub fn start(deps: BackendDeps) -> Result<(Self, UnboundedReceiver<Inbound>), BackendError> {
        Self::start_with(deps, Services::new)
    }

    /// [`Backend::start`] with the services `build` makes, as a test makes
    /// them on its fakes.
    pub fn start_with(
        deps: BackendDeps,
        build: impl FnOnce(ServicesDeps) -> Result<Services, OtherDirectory>,
    ) -> Result<(Self, UnboundedReceiver<Inbound>), BackendError> {
        let BackendDeps { user_data, lock, config, hid } = deps;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .thread_name("pipette-runtime")
            .enable_all()
            .build()
            .map_err(BackendError::Runtime)?;
        let context = runtime.enter();
        let (inbound, received) = unbounded_channel();

        let user_agent = format!("Pipette/{APP_VERSION}");
        // In an automated test run a request goes to the loopback interface
        // only, so that it never leaves the machine.
        let client = if e2e_run::is_e2e_run() {
            ReqwestClient::loopback_only(Limits::DEFAULT, user_agent)
        } else {
            ReqwestClient::new(Limits::DEFAULT, user_agent)
        };
        let services = Arc::new(build(ServicesDeps {
            user_data: user_data.clone(),
            lock,
            app_version: APP_VERSION.to_owned(),
            runtime: runtime.handle().clone(),
            events: Arc::new(Sink(inbound.clone())),
            config: Arc::clone(&config),
            http: Http::new(client),
        })?);
        services.start();

        let (session_parts, recording) = session_deps(&services, Arc::clone(&config), Arc::clone(&hid));
        let recorder = Arc::clone(&session_parts.recorder);
        let session = pipette_session::spawn(session_parts).map_err(BackendError::Session)?;

        let changes = inbound.clone();
        config.subscribe(move |key, value| {
            let _ = changes.send(Inbound::Config(key.to_owned(), value.clone()));
        });

        drop(context);
        let backend = Self {
            runtime: Some(runtime),
            user_data,
            config,
            services,
            session,
            recording: Arc::new(recording),
            recorder,
            hid,
            inbound,
            quit_deadline: Cell::new(QUIT_DEADLINE),
            quit_fault: Cell::new(false),
            quit_progress: Arc::default(),
            writes: PendingWrites::default(),
        };
        backend.refresh_sync_readiness();
        Ok((backend, received))
    }

    /// Where a typing test's analytics go: the session's own queue, which the
    /// quit waits for.
    pub fn recorder(&self) -> Arc<dyn TypingRecorder> {
        Arc::clone(&self.recorder)
    }

    pub fn user_data(&self) -> &Path {
        &self.user_data
    }

    /// The background tasks that write the user's files, which the quit waits
    /// for.
    pub fn writes(&self) -> &PendingWrites {
        &self.writes
    }

    /// Tells the session whether cloud sync can run. The key store is asked
    /// only while auto sync is on; without it sync does not run whatever the
    /// account says.
    pub fn refresh_sync_readiness(&self) {
        let services = Arc::clone(&self.services);
        let config = Arc::clone(&self.config);
        let session = self.session.clone();
        drop(self.services.spawn(async move {
            let auto_sync = matches!(config.get("autoSync"), Ok(Some(Value::Bool(true))));
            let readiness =
                if auto_sync { sync_readiness(services, config).await } else { SyncReadiness::default() };
            session.set_sync_readiness(readiness);
        }));
    }

    /// The sender of what reaches the main thread from outside it.
    pub fn inbound(&self) -> UnboundedSender<Inbound> {
        self.inbound.clone()
    }

    /// The background threads.
    pub fn runtime(&self) -> Option<tokio::runtime::Handle> {
        self.runtime.as_ref().map(|runtime| runtime.handle().clone())
    }

    pub fn forward(&self, event: &Event) {
        forward_event(&self.session, event);
    }

    /// Turns SIGTERM and SIGINT into [`Inbound::Quit`].
    #[cfg(unix)]
    pub fn listen_for_termination(&self) {
        use tokio::signal::unix::{SignalKind, signal};
        let Some(runtime) = &self.runtime else { return };
        // `signal` needs the runtime's reactor.
        let _context = runtime.enter();
        for (kind, name) in [(SignalKind::terminate(), "SIGTERM"), (SignalKind::interrupt(), "SIGINT")] {
            // Installed here, so that a signal sent before the task runs is
            // kept by the stream.
            let mut stream = match signal(kind) {
                Ok(stream) => stream,
                Err(err) => {
                    log::error!("failed to listen for {name}: {err}");
                    continue;
                }
            };
            let inbound = self.inbound.clone();
            runtime.spawn(async move {
                while stream.recv().await.is_some() {
                    log::info!("[quit] {name} received");
                    let _ = inbound.send(Inbound::Quit(name));
                }
            });
        }
    }

    #[cfg(not(unix))]
    pub fn listen_for_termination(&self) {}

    /// How long the whole quit may take; [`QUIT_DEADLINE`] unless a test
    /// says otherwise.
    pub fn set_quit_deadline(&self, deadline: Duration) {
        self.quit_deadline.set(deadline);
    }

    /// Makes the next quit sequence panic in its first step, for a test.
    pub fn fail_next_quit(&self) {
        self.quit_fault.set(true);
    }

    /// The quit sequence: the session's shutdown, the recorder's drained,
    /// then the services' quit, all within one deadline, each getting what
    /// is left of it. A part that does not end in time is left, and named in
    /// the pending marker.
    pub fn quit_sequence(&self) -> JoinHandle<()> {
        let deadline = self.quit_deadline.get();
        let session = self.session.clone();
        let recording = Arc::clone(&self.recording);
        let services = Arc::clone(&self.services);
        let progress = Arc::clone(&self.quit_progress);
        let writes = self.writes.clone();
        let user_data = self.user_data.clone();
        let fault = self.quit_fault.replace(false);
        // The sync counts as quitting from here on: polling stops and no
        // flush is scheduled. The future is dropped before it runs.
        drop(services.quit(deadline));
        // Noted before the task runs: the system can end the app before it does.
        progress.enter(Some(SESSION_STEP));
        self.services.spawn(async move {
            let started = Instant::now();
            let left = || deadline.saturating_sub(started.elapsed());
            let mut unfinished = None;
            assert!(!fault, "the test's failure of the quit sequence");
            if tokio::time::timeout(left(), session.shutdown()).await.is_err() {
                log::warn!("[quit] the keyboard session did not shut down in time");
                unfinished = Some(SESSION_STEP);
            }
            progress.enter(Some(RECORDS_STEP));
            if tokio::time::timeout(left(), recording.drained()).await.is_err() {
                log::warn!("[quit] the typing records were not written in time");
                unfinished = unfinished.or(Some(RECORDS_STEP));
            }
            // Before the services' quit, whose flush sends what they wrote.
            progress.enter(Some(WRITES_STEP));
            if tokio::time::timeout(left(), writes.drained()).await.is_err() {
                log::warn!("[quit] the user's files were not written in time");
                unfinished = unfinished.or(Some(WRITES_STEP));
            }
            progress.enter(None);
            let outcome = services.quit(left()).await;
            log::info!("[quit] the services have quit: {outcome:?}");
            if let Some(step) = unfinished
                && !progress.interrupted.load(Ordering::SeqCst)
            {
                write_marker(&user_data, step, deadline).await;
            }
        })
    }

    /// Records that a second request ends the app while the quit runs.
    pub fn record_interrupted_quit(&self) {
        self.quit_progress.interrupted.store(true, Ordering::SeqCst);
        let step = self.quit_progress.running();
        let phase = self.services.quit_guard().running_phase().or(step);
        log::warn!(
            "[quit] the app ends while quitting during {}; exiting now",
            phase.unwrap_or("(between phases)")
        );
        self.block_on(record_interruption(phase, self.quit_deadline.get(), &self.user_data));
    }

    /// Runs `future` to its end on this thread, holding it.
    pub fn block_on<F: Future>(&self, future: F) -> Option<F::Output> {
        self.runtime.as_ref().map(|runtime| runtime.block_on(future))
    }
}
