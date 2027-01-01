// SPDX-License-Identifier: GPL-2.0-or-later
// The tools on the real services and session, over a temporary userData
// directory and the virtual keyboard, with a stand-in for the application.
// No real device, key store or server is reached.

#![allow(clippy::unwrap_used, clippy::expect_used, dead_code)]

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use pipette_app_config::AppConfigStore;
use pipette_hid::{
    HidBackend, HidError, HidHandle, HidService, RawDeviceInfo, Timing, VirtualDeviceController,
    VirtualDeviceMode,
};
use pipette_mcp_tools::{
    Answer, AppPort, ApprovalRequest, Cancel, Changed, Export, Exported, McpTools, McpToolsDeps, Outcome,
};
use pipette_net::{Http, HttpError, HttpReply, HttpRequest};
use pipette_secret_store::MemoryKeystore;
use pipette_services::events::{Event, EventSink};
use pipette_services::owner::UserDataLock;
use pipette_services::test_support::Fakes;
use pipette_services::{Services, ServicesDeps, sync};
use pipette_session::services_adapter::{Recording, session_deps};
use pipette_session::{SessionHandle, Snapshot};
use pipette_stats::LocalZone;
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::runtime::Runtime;
use tokio::sync::oneshot;

const WAIT: Duration = Duration::from_secs(30);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How the stand-in answers the next approvals.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Answers {
    #[default]
    Approve,
    Reject,
    /// Waits for [`App::settle`].
    Hold,
}

#[derive(Default)]
pub struct App {
    pub answers: Mutex<Answers>,
    pub asked: Mutex<Vec<(ApprovalRequest, String)>>,
    held: Mutex<Option<oneshot::Sender<Outcome>>>,
    /// The token of the last request, cancelled when it is taken down.
    pub token: Mutex<Option<Cancel>>,
    pub done: AtomicUsize,
    pub exports: Mutex<Vec<(String, Option<String>)>>,
    pub changed: Mutex<Vec<Changed>>,
    pub quitting: AtomicBool,
}

impl App {
    pub fn settle(&self, outcome: Outcome) {
        let held = lock(&self.held).take().expect("a request waits");
        let _ = held.send(outcome);
    }

    pub fn requests(&self) -> Vec<ApprovalRequest> {
        lock(&self.asked).iter().map(|(request, _)| request.clone()).collect()
    }
}

struct Port(Arc<App>);

impl AppPort for Port {
    fn approve(&self, request: ApprovalRequest, keyboard: String, cancel: Cancel) -> Answer<Outcome> {
        lock(&self.0.asked).push((request, keyboard));
        *lock(&self.0.token) = Some(cancel);
        let answers = *lock(&self.0.answers);
        match answers {
            Answers::Approve => Box::pin(async { Outcome::Approved }),
            Answers::Reject => Box::pin(async { Outcome::Rejected }),
            Answers::Hold => {
                let (send, receive) = oneshot::channel();
                *lock(&self.0.held) = Some(send);
                Box::pin(async move { receive.await.unwrap_or(Outcome::Cancelled) })
            }
        }
    }

    fn approval_done(&self) {
        self.0.done.fetch_add(1, Ordering::SeqCst);
    }

    fn export(&self, export: Export) -> Answer<Exported> {
        lock(&self.0.exports).push((export.file_name, export.text));
        Box::pin(async { Exported::Saved(Some("/chosen/keymap.vil".into())) })
    }

    fn changed(&self, changed: Changed) {
        lock(&self.0.changed).push(changed);
    }

    fn quitting(&self) -> bool {
        self.0.quitting.load(Ordering::SeqCst)
    }
}

struct Sink;

impl EventSink for Sink {
    fn emit(&self, _: Event) {}
}

struct NoHardware;

impl HidBackend for NoHardware {
    fn enumerate(&self) -> Result<Vec<RawDeviceInfo>, HidError> {
        Ok(Vec::new())
    }

    fn open_path(&self, _: &std::ffi::CString) -> Result<Arc<dyn HidHandle>, HidError> {
        Err(HidError::NotOpen)
    }
}

fn token_endpoint(_: HttpRequest) -> Result<HttpReply, HttpError> {
    Err(HttpError::Network("offline".to_owned()))
}

pub struct Rig {
    pub dir: TempDir,
    pub runtime: Runtime,
    pub services: Arc<Services>,
    pub session: SessionHandle,
    pub hid: Arc<HidService>,
    pub tools: Arc<McpTools>,
    pub app: Arc<App>,
    _recording: Recording,
}

/// The services, the session and the tools, with no keyboard open.
pub fn start() -> Rig {
    let dir = TempDir::new().unwrap();
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
    let entered = runtime.enter();
    let user_data = dir.path().to_path_buf();
    let config = Arc::new(AppConfigStore::open(&user_data));
    let auth = sync::auth_config(
        "http://127.0.0.1:9/auth".to_owned(),
        "http://127.0.0.1:9/token".to_owned(),
        Arc::new(token_endpoint),
    );
    let fakes = Fakes {
        keystore: Arc::new(MemoryKeystore::default()),
        auth,
        drive: Arc::new(pipette_drive::fake::InMemoryDrive::new()),
    };
    let deps = ServicesDeps {
        user_data: user_data.clone(),
        lock: UserDataLock::take(&user_data).unwrap(),
        app_version: "0.0.0".to_owned(),
        runtime: runtime.handle().clone(),
        events: Arc::new(Sink),
        config: Arc::clone(&config),
        http: Http::new(|_: &str| Err(HttpError::Network("offline".to_owned()))),
    };
    let services = Arc::new(Services::with_fakes(deps, fakes).unwrap());
    let started = std::time::Instant::now();
    let now = move || u64::try_from(started.elapsed().as_millis()).unwrap_or_default();
    let timing = Timing::new(now, std::thread::sleep);
    let hid = Arc::new(HidService::with_backend(Box::new(NoHardware), VirtualDeviceMode::Only, timing));
    let (parts, recording) = session_deps(&services, config, Arc::clone(&hid));
    let session = pipette_session::spawn(parts).unwrap();
    let app = Arc::new(App::default());
    let tools = Arc::new(McpTools::new(McpToolsDeps {
        session: session.clone(),
        services: Arc::clone(&services),
        app: Arc::new(Port(Arc::clone(&app))),
        zone: LocalZone::utc(),
        now_ms: Arc::new(|| 1_781_524_800_000.0),
        app_version: "1.2.3".to_owned(),
    }));
    drop(entered);
    Rig { dir, runtime, services, session, hid, tools, app, _recording: recording }
}

/// Waits until `done`.
pub fn until(what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < WAIT, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

impl Rig {
    /// [`start`] with the virtual keyboard open and its settings read.
    pub fn connected() -> Self {
        let rig = start();
        rig.connect();
        rig
    }

    pub fn connect(&self) {
        let device = self.hid.list_interfaces().unwrap().remove(0);
        self.session.connect(device).wait().unwrap().unwrap();
        until("the settings", || self.snap().settings.is_some());
    }

    pub fn disconnect(&self) {
        let snapshot = self.snap();
        self.session.on(&snapshot).disconnect().wait().unwrap().unwrap();
    }

    pub fn snap(&self) -> Arc<Snapshot> {
        self.session.snapshot()
    }

    pub fn device(&self) -> VirtualDeviceController {
        self.hid.virtual_device()
    }

    pub fn key(&self, layer: u8, row: u8, col: u8) -> i64 {
        self.snap().keyboard.as_ref().unwrap().keycode(layer, row, col).unwrap()
    }

    pub fn run(&self, tool: &str, args: Value) -> Result<Value, String> {
        self.runtime.block_on(self.tools.run(tool, &args, Cancel::new()))
    }

    /// Runs `tool` on the runtime; the answer comes through the handle.
    pub fn spawn(
        &self,
        tool: &'static str,
        args: Value,
        cancel: Cancel,
    ) -> tokio::task::JoinHandle<Result<Value, String>> {
        let tools = Arc::clone(&self.tools);
        self.runtime.spawn(async move { tools.run(tool, &args, cancel).await })
    }

    pub fn join(&self, task: tokio::task::JoinHandle<Result<Value, String>>) -> Result<Value, String> {
        self.runtime.block_on(task).unwrap()
    }

    /// Holds the unlock keys until the keyboard is unlocked.
    pub fn hold_unlock_keys(&self) {
        self.device().set_unlock_counter_max(3);
        self.device().hold_keys(&[(0, 0), (0, 1)]);
        until("the unlock", || self.snap().keyboard.as_ref().is_some_and(|k| k.unlocked()));
        self.device().release_all();
    }

    pub fn backups(&self) -> Vec<Value> {
        let answer = self.run("list_backups", json!({})).unwrap();
        answer["backups"].as_array().unwrap().clone()
    }
}
