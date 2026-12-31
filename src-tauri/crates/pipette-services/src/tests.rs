// SPDX-License-Identifier: GPL-2.0-or-later
//! The assembly of the services, with an in-memory key store and Drive, a
//! fixed machine id, a token endpoint that always answers and a Hub that is
//! a fake one or refuses every request.

use std::future::Future;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::task::{Context, Poll, Wake, Waker};
use std::time::{Duration, Instant};

use pipette_app_config::Value;
use pipette_drive::fake::InMemoryDrive;
use pipette_hub::fake::FakeHub;
use pipette_hub::packs::{self, PackKind};
use pipette_hub::{HubDestination, HubRequesters};
use pipette_js_json::{JsString, parse};
use pipette_net::{HttpError, HttpReply, HttpRequest, HttpRequester, RequestFuture};
use pipette_pack_stores::Cached;
use pipette_pack_stores::i18n::SavePackInput;
use pipette_secret_store::{MemoryKeystore, SecretKind};
use pipette_sync_pending::Scheduler;
use pipette_sync_runtime::{SyncDirection, SyncProgress, SyncStatus, ValidatedPasswordCheck};
use pipette_typing_analytics::DeleteScope;
use pipette_typing_analytics::sync_units::typing_deleted_ranges_sync_unit;
use tempfile::TempDir;
use zeroize::Zeroizing;

use super::*;
use crate::events::Event;
use crate::owner::UserDataLock;
use crate::shutdown::{ExitDecision, PENDING_MARKER_FILE, QUIT_DEADLINE, QuitOutcome};

const DEADLINE: Duration = Duration::from_secs(10);

/// An id_token whose `sub` is `me`.
const ID_TOKEN: &str = "x.eyJzdWIiOiJtZSJ9.x";

#[derive(Default)]
struct Recorded(Mutex<Vec<Event>>);

impl Recorded {
    fn events(&self) -> Vec<Event> {
        self.0.lock().unwrap().clone()
    }
}

impl EventSink for Recorded {
    fn emit(&self, event: Event) {
        self.0.lock().unwrap().push(event);
    }
}

/// Drops every task: the delayed writes never run.
struct NoWrites;

impl Scheduler for NoWrites {
    fn schedule(&self, _: Duration, _: Box<dyn FnOnce() + Send>) {}
}

/// The pending units as the next launch reads them.
fn restored_pending(user_data: &Path) -> PendingStore {
    pending::restore_with(user_data, Arc::new(NoWrites), Arc::new(Recorded::default()))
}

fn deps(
    user_data: &Path,
    events: Arc<Recorded>,
    config: Arc<AppConfigStore>,
    runtime: Handle,
) -> ServicesDeps {
    ServicesDeps {
        user_data: user_data.to_path_buf(),
        lock: UserDataLock::take(user_data).unwrap(),
        app_version: "0.0.0".to_owned(),
        runtime,
        events,
        config,
        http: Http::new(|_: &str| Err(HttpError::Network("offline".to_owned()))),
    }
}

/// The Hub the services are built with.
struct TestHub {
    destination: HubDestination,
    requester: Arc<dyn HttpRequester>,
}

impl TestHub {
    fn refusing() -> Self {
        Self {
            destination: HubDestination::resolve(false, &|_| None),
            requester: Arc::new(|_: HttpRequest| Err(HttpError::Refused("test".to_owned()))),
        }
    }
}

/// The token endpoint: every request gets new tokens of `me`.
fn token_endpoint(_: HttpRequest) -> Result<HttpReply, HttpError> {
    let body =
        format!(r#"{{"access_token":"a","refresh_token":"r","expires_in":3600,"id_token":"{ID_TOKEN}"}}"#);
    Ok(HttpReply { status: 200, retry_after: None, content_type: None, body: body.into_bytes() })
}

fn backends(user_data: &Path, hub: TestHub, drive: Arc<InMemoryDrive>) -> Backends {
    let auth = sync::auth_config(
        "http://127.0.0.1:9/auth".to_owned(),
        "http://127.0.0.1:9/token".to_owned(),
        Arc::new(token_endpoint),
    );
    Backends {
        keystore: Arc::new(MemoryKeystore::default()),
        auth,
        drive: Box::new(move |_| drive),
        identity: MachineIdentity::new(user_data, Arc::new(RandomUuid), Box::new(|| Ok("machine".into()))),
        hub: Box::new(move |auth| {
            let id_tokens: Arc<dyn pipette_hub::IdTokenSource> =
                Arc::new(|| Some("test:alice@example.com".to_owned()));
            hub::build(hub.destination, HubRequesters::single(hub.requester), id_tokens, Some(auth))
        }),
    }
}

struct Built {
    services: Services,
    config: Arc<AppConfigStore>,
    drive: Arc<InMemoryDrive>,
}

fn build(user_data: &Path, events: Arc<Recorded>, auto_sync: bool, hub: TestHub) -> Built {
    let config = Arc::new(AppConfigStore::open(user_data));
    config.set("autoSync", Value::Bool(auto_sync)).unwrap();
    let deps = deps(user_data, events, Arc::clone(&config), Handle::current());
    let drive = Arc::new(InMemoryDrive::new());
    let services = Services::assemble(deps, backends(user_data, hub, Arc::clone(&drive)));
    Built { services, config, drive }
}

fn services(user_data: &Path, events: Arc<Recorded>, auto_sync: bool) -> Services {
    build(user_data, events, auto_sync, TestHub::refusing()).services
}

/// Stores the tokens of a sign-in of `me`, as the last run left them.
async fn store_sign_in(services: &Services) {
    let tokens = format!(r#"{{"accessToken":"a","expiresAt":4102444800000,"idToken":"{ID_TOKEN}"}}"#);
    services.secrets.secrets.store(SecretKind::OauthTokens, tokens.as_bytes()).await.unwrap();
}

async fn until(what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < DEADLINE, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// One typed character on a keyboard `0xA1`.
async fn type_a_key(services: &Services) {
    let event = parse(
        r#"{"kind":"char","key":"a","ts":1776168000000,"keyboard":{"uid":"0xA1","vendorId":1,"productId":2,"productName":"K"}}"#,
    )
    .unwrap();
    services.recorder.ingest(&event).await.unwrap();
}

/// The day files the recording of `0xA1` wrote.
fn day_files(user_data: &Path) -> Vec<String> {
    let devices = user_data.join("sync/keyboards/0xA1/devices");
    let Ok(devices) = std::fs::read_dir(devices) else { return Vec::new() };
    devices
        .flat_map(|device| std::fs::read_dir(device.unwrap().path()).unwrap())
        .map(|day| day.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".jsonl"))
        .collect()
}

#[tokio::test]
async fn a_store_change_is_pending_told_and_arms_the_flush() {
    let user_data = TempDir::new().unwrap();
    let events = Arc::new(Recorded::default());
    let services = services(user_data.path(), Arc::clone(&events), false);
    assert_eq!(services.triggers.flusher().due_in(), None);

    services.stores.notify("favorites/macro");

    assert!(services.pending.has_pending_changes());
    assert!(services.triggers.flusher().due_in().is_some());
    assert_eq!(events.events(), [Event::SyncPendingStatus(true)]);
}

#[tokio::test]
async fn building_starts_nothing_until_start() {
    let user_data = TempDir::new().unwrap();
    let services = services(user_data.path(), Arc::new(Recorded::default()), true);
    let database = user_data.path().join("local/typing-analytics.db");
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!services.triggers.poller().is_polling());
    assert!(!database.exists());

    services.start();
    assert!(services.triggers.poller().is_polling());
    until("the analytics database", || database.exists()).await;
    services.start();
}

#[tokio::test]
async fn the_parts_share_one_sync_runtime() {
    let user_data = TempDir::new().unwrap();
    let services = services(user_data.path(), Arc::new(Recorded::default()), false);
    services.sync_runtime.set_quitting();
    assert!(services.preflight.runtime().is_quitting());
}

#[tokio::test]
async fn start_hands_the_pending_units_to_the_signed_in_account() {
    let user_data = TempDir::new().unwrap();
    let last_run = restored_pending(user_data.path());
    last_run.adopt_for_account(Some("other"));
    last_run.notify_change("favorites/macro");
    last_run.persist_now();
    let services = services(user_data.path(), Arc::new(Recorded::default()), false);
    store_sign_in(&services).await;
    assert_eq!(services.pending.owner(), Some(JsString::from("other")));

    services.start();

    until("the handover", || services.pending.owner() == Some(JsString::from("me"))).await;
    // The other account's unit is held for it.
    assert!(!services.pending.has_pending_changes());
}

#[tokio::test]
async fn start_recovers_an_unfinished_password_change() {
    let user_data = TempDir::new().unwrap();
    let services = services(user_data.path(), Arc::new(Recorded::default()), false);
    // Keys a change stored before it wrote its state: the recovery removes
    // them.
    let secrets = &services.secrets.secrets;
    secrets.store(SecretKind::SyncPasswordChangeKeys, b"keys").await.unwrap();

    services.start();

    let start = Instant::now();
    while secrets.retrieve(SecretKind::SyncPasswordChangeKeys).await.is_ok() {
        assert!(start.elapsed() < DEADLINE, "timed out waiting for the recovery");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn start_checks_the_sync_format_of_a_signed_in_account() {
    let user_data = TempDir::new().unwrap();
    let events = Arc::new(Recorded::default());
    let services = services(user_data.path(), Arc::clone(&events), false);
    store_sign_in(&services).await;

    services.start();

    until("the format status", || {
        events.events().iter().any(|event| matches!(event, Event::SyncFormatStatusChanged(Some(_))))
    })
    .await;
}

/// The deleted-ranges files are synced units: the analytics write one under
/// the same lock as a merge of it does.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_analytics_write_under_the_locks_of_the_stores() {
    let user_data = TempDir::new().unwrap();
    let services = services(user_data.path(), Arc::new(Recorded::default()), false);
    services.analytics.ready().await.unwrap();
    let unit = typing_deleted_ranges_sync_unit("0xA1", &services.analytics.machine_hash().unwrap());

    let (held, is_held) = std::sync::mpsc::channel();
    let (release, released) = std::sync::mpsc::channel::<()>();
    let stores = services.stores.clone();
    let holder = std::thread::spawn(move || {
        stores.locks().with_write_lock(&unit, || {
            held.send(()).unwrap();
            released.recv_timeout(DEADLINE).unwrap();
        });
    });
    is_held.recv_timeout(DEADLINE).unwrap();

    let ops = Arc::clone(&services.data_ops);
    let delete = tokio::spawn(async move {
        let cutoff = ops.analytics().now_ms();
        ops.delete_all_for_keyboard("0xA1", cutoff, DeleteScope::Own).await.map(|_| ())
    });
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!delete.is_finished(), "the delete did not wait for the lock");

    release.send(()).unwrap();
    holder.join().unwrap();
    delete.await.unwrap().unwrap();
}

#[tokio::test]
async fn the_progress_of_a_sync_pass_is_sent_as_an_event() {
    let user_data = TempDir::new().unwrap();
    let events = Arc::new(Recorded::default());
    let services = services(user_data.path(), Arc::clone(&events), false);
    let progress = SyncProgress::new(SyncDirection::Upload, SyncStatus::Syncing);

    services.sync_runtime.progress().emit(&progress);

    assert_eq!(events.events(), [Event::SyncProgress(progress)]);
}

#[tokio::test]
async fn auto_sync_follows_the_config() {
    let user_data = TempDir::new().unwrap();
    let Built { services, config, .. } =
        build(user_data.path(), Arc::new(Recorded::default()), false, TestHub::refusing());

    // As a WebView's settings screen sets it, and as a native one does.
    config.set_from_renderer("autoSync", Some("true")).unwrap();
    assert!(services.triggers.poller().is_polling());
    config.set("autoSync", Value::Bool(false)).unwrap();
    assert!(!services.triggers.poller().is_polling());
    config.set("autoSync", Value::Bool(true)).unwrap();
    assert!(services.triggers.poller().is_polling());
}

#[tokio::test]
async fn dropping_the_services_stops_the_triggers() {
    let user_data = TempDir::new().unwrap();
    let Built { services, config, .. } =
        build(user_data.path(), Arc::new(Recorded::default()), true, TestHub::refusing());
    services.start();
    services.stores.notify("favorites/macro");
    let (triggers, stores, runtime) =
        (Arc::clone(&services.triggers), services.stores.clone(), services.sync_runtime.clone());
    assert!(triggers.poller().is_polling());
    assert!(triggers.flusher().due_in().is_some());

    drop(services);

    assert!(!triggers.poller().is_polling());
    assert_eq!(triggers.flusher().due_in(), None);
    assert!(runtime.is_quitting());
    // Nothing arms them again: not a change of a store, not a download's
    // start of polling, not the config.
    stores.notify("favorites/macro");
    assert_eq!(triggers.flusher().due_in(), None);
    triggers.poller().start_polling_if_auto_sync();
    assert!(!triggers.poller().is_polling());
    config.set_from_renderer("autoSync", Some("true")).unwrap();
    assert!(!triggers.poller().is_polling());
}

/// A waker of an executor that is not Tokio's.
struct Unpark(std::thread::Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

fn block_on_without_tokio<F: Future>(future: F) -> F::Output {
    let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
    let mut context = Context::from_waker(&waker);
    let mut future = std::pin::pin!(future);
    let start = Instant::now();
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut context) {
            return output;
        }
        assert!(start.elapsed() < DEADLINE, "the future did not end");
        std::thread::park_timeout(Duration::from_millis(100));
    }
}

#[test]
fn an_executor_outside_tokio_awaits_a_spawned_call() {
    fn shared_between_threads<T: Send + Sync>() {}
    shared_between_threads::<Services>();

    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
    let user_data = TempDir::new().unwrap();
    let config = Arc::new(AppConfigStore::open(user_data.path()));
    let deps = deps(user_data.path(), Arc::default(), config, runtime.handle().clone());
    let backends = backends(user_data.path(), TestHub::refusing(), Arc::new(InMemoryDrive::new()));
    let services = Arc::new(Services::assemble(deps, backends));

    let signing_out = Arc::clone(&services);
    let call = services.spawn(async move {
        // A timer panics outside a Tokio runtime.
        tokio::time::sleep(Duration::from_millis(10)).await;
        signing_out.sign_out().await.map_err(|err| err.to_string())
    });

    assert_eq!(block_on_without_tokio(call).unwrap(), Ok(()));
}

#[test]
fn a_password_is_rated_for_an_executor_outside_tokio() {
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
    let user_data = TempDir::new().unwrap();
    let config = Arc::new(AppConfigStore::open(user_data.path()));
    let deps = deps(user_data.path(), Arc::default(), config, runtime.handle().clone());
    let backends = backends(user_data.path(), TestHub::refusing(), Arc::new(InMemoryDrive::new()));
    let services = Services::assemble(deps, backends);

    let rating = services.rate_password(Zeroizing::new("correct horse battery staple".to_owned()));
    assert_eq!(block_on_without_tokio(rating).unwrap().score, 4);
}

/// The browser of a sign-in: comes back with a code at once.
struct Approves;

impl BrowserOpener for Approves {
    fn open(&self, url: &str) -> Result<(), String> {
        let after = |marker: &str| {
            let from = url.find(marker).unwrap() + marker.len();
            url[from..].chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>()
        };
        let port: u16 = after("127.0.0.1%3A").parse().unwrap();
        let state = after("state=");
        std::thread::spawn(move || {
            let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
            write!(stream, "GET /?code=c&state={state} HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
            let _ = stream.read_to_end(&mut Vec::new());
        });
        Ok(())
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sign_in_starts_the_sync_and_a_sign_out_stops_it() {
    let user_data = TempDir::new().unwrap();
    let services = services(user_data.path(), Arc::new(Recorded::default()), true);
    services.pending.notify_change("favorites/macro");
    assert!(!services.triggers.poller().is_polling());
    assert_eq!(services.triggers.flusher().due_in(), None);

    services.sign_in(&Approves).await.unwrap();

    assert!(services.secrets.auth.is_authenticated().await);
    assert!(services.triggers.poller().is_polling());
    assert!(services.triggers.flusher().due_in().is_some());

    services.sign_out().await.unwrap();

    assert!(!services.secrets.auth.is_authenticated().await);
    assert!(!services.triggers.poller().is_polling());
}

/// A sign-out forgets the preflight's caches through the sign-in's account
/// listener, bumping the sign-out generation once.
#[tokio::test]
async fn a_sign_out_forgets_the_preflight_caches_once() {
    let user_data = TempDir::new().unwrap();
    let services = services(user_data.path(), Arc::new(Recorded::default()), false);
    let runtime = services.sync_runtime.clone();
    runtime.credentials().set_validated_password_check(ValidatedPasswordCheck {
        id: "check".to_owned(),
        modified_time: "2026-10-01T00:00:00.000Z".to_owned(),
        password_fingerprint: [0; 32],
    });
    let generation = services.preflight.sync_format_generation();

    services.sign_out().await.unwrap();

    assert!(runtime.credentials().validated_password_check().is_none());
    assert_eq!(services.preflight.sync_format_generation(), generation + 1);
}

#[tokio::test]
async fn a_stored_password_starts_the_sync() {
    let user_data = TempDir::new().unwrap();
    let services = services(user_data.path(), Arc::new(Recorded::default()), true);
    store_sign_in(&services).await;
    services.pending.notify_change("favorites/macro");

    services.set_password("correct horse").await.unwrap();

    assert!(services.triggers.poller().is_polling());
    assert!(services.triggers.flusher().due_in().is_some());

    services.triggers.signed_out();
    services.triggers.flusher().clear_timer();
    let refused = services.replace_password("").await.map_err(|err| err.to_string());
    assert_eq!(refused, Err("Invalid password".to_owned()));
    assert!(!services.triggers.poller().is_polling());
    services.replace_password("correct horse").await.unwrap();
    assert!(services.triggers.poller().is_polling());
    assert!(services.triggers.flusher().due_in().is_some());
}

#[tokio::test]
async fn a_quit_leaves_the_typing_and_the_store_change_on_disk() {
    let user_data = TempDir::new().unwrap();
    let services = services(user_data.path(), Arc::new(Recorded::default()), false);
    type_a_key(&services).await;
    pipette_keyboard_stores::keyboard_meta_name_if_missing(&services.stores, Some("0xA1"), Some("Board"))
        .unwrap();
    let store_unit = restored_units(user_data.path(), &services);
    assert!(day_files(user_data.path()).is_empty());

    assert_eq!(services.quit_guard().on_exit_requested(), ExitDecision::StartSequence);
    let outcome = services.spawn(services.quit(QUIT_DEADLINE)).await.unwrap();

    assert!(matches!(outcome, QuitOutcome::Completed { .. }), "{outcome:?}");
    assert!(!user_data.path().join(PENDING_MARKER_FILE).exists());
    assert_eq!(services.quit_guard().on_exit_requested(), ExitDecision::Exit);
    // The guard is finished: an exit waiting for it goes ahead at once.
    let waiting = Instant::now();
    services.quit_guard().wait_until_finished(DEADLINE);
    assert!(waiting.elapsed() < Duration::from_secs(1));
    // What the next launch finds.
    let days = day_files(user_data.path());
    assert_eq!(days.len(), 1, "{days:?}");
    let pending = restored_pending(user_data.path());
    assert!(pending.has_pending_changes());
    let written = std::fs::read_to_string(user_data.path().join("local/sync-pending.json")).unwrap();
    for unit in [store_unit.as_str(), "keyboards/0xA1/devices/"] {
        assert!(written.contains(unit), "{unit}: {written}");
    }
}

/// Writes the pending units now and returns the one the store change left.
fn restored_units(user_data: &Path, services: &Services) -> String {
    services.pending.persist_now();
    let written = std::fs::read_to_string(user_data.join("local/sync-pending.json")).unwrap();
    let written: serde_json::Value = serde_json::from_str(&written).unwrap();
    written["units"][0].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn a_quit_that_a_sync_pass_holds_up_still_writes_what_is_left() {
    let user_data = TempDir::new().unwrap();
    let services = services(user_data.path(), Arc::new(Recorded::default()), false);
    type_a_key(&services).await;
    let _pass = services.sync_runtime.try_claim_sync_lock(true).unwrap();

    let outcome = services.quit(Duration::from_secs(2)).await;

    assert_eq!(outcome, QuitOutcome::DeadlineReached { unfinished: Some("inFlightSync") });
    assert!(services.quit_guard().is_quitting());
    // The recording ran before the wait for the pass.
    assert_eq!(day_files(user_data.path()).len(), 1);
    let marker = std::fs::read_to_string(user_data.path().join(PENDING_MARKER_FILE)).unwrap();
    assert_eq!(marker, r#"{"unfinishedPhase":"inFlightSync","deadlineMs":2000}"#);
    let written = std::fs::read_to_string(user_data.path().join("local/sync-pending.json")).unwrap();
    assert!(written.contains("keyboards/0xA1/devices/"), "{written}");
}

/// The recording is written before the pending units are flushed, so what it
/// wrote goes up with the rest.
#[tokio::test]
async fn a_quit_uploads_what_the_recording_leaves() {
    let user_data = TempDir::new().unwrap();
    let Built { services, drive, .. } = build(user_data.path(), Arc::default(), true, TestHub::refusing());
    store_sign_in(&services).await;
    services.set_password("correct horse").await.unwrap();
    type_a_key(&services).await;

    let outcome = services.quit(QUIT_DEADLINE).await;

    assert!(matches!(outcome, QuitOutcome::Completed { .. }), "{outcome:?}");
    assert!(!services.pending.has_pending_changes());
    let uploaded: Vec<String> = drive.files().into_iter().map(|stored| stored.file.name).collect();
    assert!(uploaded.iter().any(|name| name.contains("devices")), "{uploaded:?}");
}

/// The password change stops first: nothing else of the quit runs until it
/// has ended.
#[tokio::test]
async fn a_quit_waits_for_a_running_password_change_before_anything_else() {
    let user_data = TempDir::new().unwrap();
    let services = services(user_data.path(), Arc::default(), false);
    services.analytics.ready().await.unwrap();
    type_a_key(&services).await;
    let runtime = services.sync_runtime.clone();
    let change = runtime.try_start_password_change().unwrap();
    let (watcher, dir) = (runtime.clone(), user_data.path().to_path_buf());
    let stopping = tokio::spawn(async move {
        watcher.quitting().await;
        tokio::time::sleep(Duration::from_millis(400)).await;
        let written_meanwhile = day_files(&dir);
        drop(change);
        written_meanwhile
    });

    services.quit(QUIT_DEADLINE).await;

    assert!(!runtime.password_change_running());
    assert_eq!(stopping.await.unwrap(), Vec::<String>::new());
    assert_eq!(day_files(user_data.path()).len(), 1);
}

#[tokio::test]
async fn a_quit_stops_the_hub_background_before_it_saves() {
    let user_data = TempDir::new().unwrap();
    let gate = Gated::new();
    let services = build(user_data.path(), Arc::default(), false, gate.hub(LOOPBACK)).services;
    stale_pack(&services).await;
    gate.open.store(false, Ordering::SeqCst);
    gate.sent.store(0, Ordering::SeqCst);
    services.start_hub_background();
    until("the timestamps request", || gate.sent() > 0).await;

    assert_eq!(services.quit_guard().on_exit_requested(), ExitDecision::StartSequence);
    gate.open.store(true, Ordering::SeqCst);
    tokio::time::sleep(Duration::from_millis(300)).await;

    assert!(services.hub.startup_sync_result().is_none());
    let index = std::fs::read_to_string(user_data.path().join("sync/i18n/index.json")).unwrap();
    assert!(index.contains("2000-01-01"), "{index}");
}

#[tokio::test]
async fn the_lock_of_another_directory_builds_nothing() {
    let (locked, user_data) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let config = Arc::new(AppConfigStore::open(user_data.path()));
    let mut deps = deps(locked.path(), Arc::default(), config, Handle::current());
    deps.user_data = user_data.path().to_path_buf();

    let refused = Services::new(deps).err().unwrap();

    assert_eq!((refused.locked.as_path(), refused.user_data.as_path()), (locked.path(), user_data.path()));
    assert!(!user_data.path().join("local").exists());
}

const LOOPBACK: &[(&str, &str)] = &[("PIPETTE_HUB_URL", "http://127.0.0.1:9")];

fn destination(vars: &'static [(&'static str, &'static str)]) -> HubDestination {
    HubDestination::resolve(true, &|name| {
        vars.iter().find(|(key, _)| *key == name).map(|(_, value)| (*value).to_owned())
    })
}

/// The fake Hub behind a gate: requests wait until it opens.
struct Gated {
    fake: Arc<FakeHub>,
    open: AtomicBool,
    sent: AtomicUsize,
}

impl HttpRequester for Gated {
    fn request(&self, request: HttpRequest) -> RequestFuture<'_> {
        self.sent.fetch_add(1, Ordering::SeqCst);
        Box::pin(async move {
            while !self.open.load(Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            self.fake.request(request).await
        })
    }
}

impl Gated {
    /// A gate that is open.
    fn new() -> Arc<Self> {
        let fake = Arc::new(FakeHub::new());
        fake.set_user("alice@example.com", Some("Alice"), None);
        Arc::new(Self { fake, open: AtomicBool::new(true), sent: AtomicUsize::new(0) })
    }

    fn sent(&self) -> usize {
        self.sent.load(Ordering::SeqCst)
    }

    fn hub(self: &Arc<Self>, vars: &'static [(&'static str, &'static str)]) -> TestHub {
        TestHub { destination: destination(vars), requester: self.clone() }
    }
}

/// A local pack linked to a post on the Hub, with a Hub time the Hub does
/// not have.
async fn stale_pack(services: &Services) {
    let stores = services.stores.clone();
    let pack = parse(r#"{"name":"Japanese","version":"1.2.0","common":{"save":"保存"}}"#).unwrap();
    let input = SavePackInput { id: Some("pack-ja".into()), pack: Some(pack.clone()), ..Default::default() };
    pipette_pack_stores::i18n::save_pack(&stores, input).unwrap();
    let mut params = pipette_js_json::Object::new();
    params.insert("entryId", "pack-ja".into());
    params.insert("pack", pack);
    packs::upload(
        services.hub.token(),
        &stores,
        PackKind::I18n,
        Some(&pipette_js_json::Value::Object(params)),
    )
    .await;
    let post = pipette_pack_stores::i18n::list_metas(&stores)
        .unwrap()
        .into_iter()
        .find_map(|meta| match meta.get("hubPostId") {
            Some(pipette_js_json::Value::String(post)) => Some(post.clone()),
            _ => None,
        })
        .unwrap();
    let stale = Cached::Set(Some(JsString::from("2000-01-01 00:00:00.000Z")));
    pipette_pack_stores::i18n::set_hub_post_id(&stores, &"pack-ja".into(), Some(&post), Cached::Keep, stale)
        .unwrap();
}

/// The launch does not wait for the update, and only the first call starts
/// one.
#[tokio::test]
async fn the_hub_background_starts_once_without_being_waited_for() {
    let user_data = TempDir::new().unwrap();
    let events = Arc::new(Recorded::default());
    let gate = Gated::new();
    let services = build(user_data.path(), Arc::clone(&events), false, gate.hub(LOOPBACK)).services;
    stale_pack(&services).await;
    gate.open.store(false, Ordering::SeqCst);
    gate.sent.store(0, Ordering::SeqCst);

    services.start_hub_background();
    // The timestamps request waits at the gate while the start has returned.
    until("the timestamps request", || gate.sent() > 0).await;
    assert!(services.hub.startup_sync_result().is_none());
    services.start_hub_background();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(gate.sent(), 1);

    gate.open.store(true, Ordering::SeqCst);
    until("the update", || services.hub.startup_sync_result().is_some()).await;
    let result = services.hub.startup_sync_result().unwrap();
    assert_eq!((result.checked, result.updated, result.errors.len()), (1, 1, 0));
    let sent = events.events().into_iter().filter(|event| *event == Event::I18nPackChanged).count();
    assert_eq!(sent, 1);
    let index = std::fs::read_to_string(user_data.path().join("sync/i18n/index.json")).unwrap();
    assert!(!index.contains("2000-01-01"), "{index}");
}

#[tokio::test]
async fn a_blocked_e2e_hub_starts_no_update() {
    let user_data = TempDir::new().unwrap();
    let gate = Gated::new();
    let services = build(user_data.path(), Arc::default(), false, gate.hub(&[("PIPETTE_E2E", "1")])).services;
    assert!(!services.hub.background_allowed());
    services.start_hub_background();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(gate.sent(), 0);
    assert!(services.hub.startup_sync_result().is_none());
}

#[tokio::test]
async fn no_update_starts_before_it_is_asked_for() {
    let user_data = TempDir::new().unwrap();
    let gate = Gated::new();
    let services = build(user_data.path(), Arc::default(), false, gate.hub(LOOPBACK)).services;
    stale_pack(&services).await;
    gate.sent.store(0, Ordering::SeqCst);

    services.start();
    tokio::time::sleep(Duration::from_millis(300)).await;

    assert_eq!(gate.sent(), 0);
    assert!(services.hub.startup_sync_result().is_none());
}
