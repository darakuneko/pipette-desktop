// SPDX-License-Identifier: GPL-2.0-or-later
//! The assembly of the services, with an in-memory key store and Drive, a
//! fixed machine id and a Hub that refuses every request.

use std::path::Path;
use std::time::{Duration, Instant};

use pipette_app_config::Value;
use pipette_drive::fake::InMemoryDrive;
use pipette_hub::{HubDestination, HubRequesters};
use pipette_net::{HttpError, HttpRequest, HttpRequester};
use pipette_secret_store::MemoryKeystore;
use tempfile::TempDir;

use super::*;
use crate::events::Event;

const DEADLINE: Duration = Duration::from_secs(10);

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

fn services(user_data: &Path, events: Arc<Recorded>, auto_sync: bool) -> Services {
    let config = Arc::new(AppConfigStore::open(user_data));
    config.set("autoSync", Value::Bool(auto_sync)).unwrap();
    let deps = ServicesDeps {
        user_data: user_data.to_path_buf(),
        app_version: "0.0.0".to_owned(),
        runtime: Handle::current(),
        events,
        config,
        http: Http::new(|_: &str| Err(HttpError::Network("offline".to_owned()))),
        quitting: Arc::new(|| false),
    };
    let offline = |_: HttpRequest| Err(HttpError::Network("offline".to_owned()));
    let backends = Backends {
        keystore: Arc::new(MemoryKeystore::default()),
        auth: sync::auth_config(String::new(), String::new(), Arc::new(offline)),
        drive: Box::new(|_| Arc::new(InMemoryDrive::new())),
        identity: MachineIdentity::new(user_data, Arc::new(RandomUuid), Box::new(|| Ok("machine".into()))),
        hub: Box::new(|auth| {
            let refuse: Arc<dyn HttpRequester> =
                Arc::new(|_: HttpRequest| Err(HttpError::Refused("test".to_owned())));
            let destination = HubDestination::resolve(false, &|_| None);
            let id_tokens = hub::google_id_tokens(Arc::clone(auth));
            hub::build(destination, HubRequesters::single(refuse), id_tokens, Some(auth))
        }),
    };
    Services::assemble(deps, backends)
}

async fn until(what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < DEADLINE, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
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
    // The quit drops the timer, so nothing runs after the test.
    assert!(services.triggers.begin_quit());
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
    services.triggers.begin_quit();
}

#[tokio::test]
async fn the_parts_share_one_sync_runtime() {
    let user_data = TempDir::new().unwrap();
    let services = services(user_data.path(), Arc::new(Recorded::default()), false);
    services.sync_runtime.set_quitting();
    assert!(services.preflight.runtime().is_quitting());
}
