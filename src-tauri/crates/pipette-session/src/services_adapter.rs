// SPDX-License-Identifier: GPL-2.0-or-later
//! The session's ports on the application's services
//! (`pipette-services`): the only part of this crate that knows them.
//!
//! The shell builds the services, then [`session_deps`], then spawns the
//! session. It hands every [`Event`] to [`forward_event`], pushes
//! [`sync_readiness`] at start and whenever the sign-in, the password or
//! `autoSync` changes, and at quit shuts the session down and awaits
//! [`Recording::drained`] before the services' own quit.

use std::sync::Arc;

use pipette_app_config::AppConfigStore;
use pipette_hid::HidService;
use pipette_js_json::Value;
use pipette_keyboard_stores::{
    SettingsWrite, StoreContext, ensure_pipette_settings_dir, keyboard_meta_name_if_missing,
    read_pipette_settings, write_pipette_settings,
};
use pipette_secret_store::SecretKind;
use pipette_services::Services;
use pipette_services::events::Event;
use pipette_sync::execute::{SyncExecuteResult, SyncExecutor};
use pipette_sync::scope::SyncScope;
use pipette_sync_runtime::SyncDirection;
use pipette_typing_analytics::keymap_snapshots::save_snapshot_request;
use pipette_typing_analytics::{Recorder, TypingAnalytics};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

use crate::clock::SystemClock;
use crate::core::{SessionDeps, SyncReadiness};
use crate::handle::SessionHandle;
use crate::ports::{
    AppSettings, CloudSync, DownloadScope, KeyboardFiles, SettingsText, SyncDone, SyncOutcome,
    TypingRecorder, WriteOutcome,
};
use crate::settings::KeyQueue;
use crate::ticket::{Reply, Ticket, ticket};

pub(crate) struct StoreFiles(pub(crate) StoreContext);

impl KeyboardFiles for StoreFiles {
    fn read_settings(&self, uid: &str) -> Result<SettingsText, String> {
        let file = read_pipette_settings(&self.0, uid).map_err(|e| e.to_string())?;
        Ok(SettingsText { content: file.content, etag: file.etag })
    }

    fn write_settings(&self, uid: &str, content: &str, etag: &str) -> Result<WriteOutcome, String> {
        match write_pipette_settings(&self.0, uid, content, etag).map_err(|e| e.to_string())? {
            SettingsWrite::Written => Ok(WriteOutcome::Written),
            SettingsWrite::Conflict => Ok(WriteOutcome::Conflict),
        }
    }

    fn ensure_dir(&self, uid: &str) -> Result<(), String> {
        ensure_pipette_settings_dir(&self.0, uid).map_err(|e| e.to_string())
    }

    fn name_if_missing(&self, uid: &str, product_name: &str) {
        if let Err(err) = keyboard_meta_name_if_missing(&self.0, Some(uid), Some(product_name)) {
            log::warn!("The keyboard {uid} could not be named: {err}");
        }
    }
}

struct ConfigSettings(Arc<AppConfigStore>);

impl AppSettings for ConfigSettings {
    fn get(&self, key: &str) -> Option<Value> {
        self.0.get(key).unwrap_or_else(|err| {
            log::warn!("The app config could not be read: {err}");
            None
        })
    }

    fn set(&self, key: &str, value: Value) -> Result<(), String> {
        self.0.set(key, value).map_err(|e| e.to_string())
    }
}

/// Hands each download to a task on the services' runtime.
struct Cloud(UnboundedSender<(DownloadScope, SyncDone)>);

impl CloudSync for Cloud {
    fn download(&self, scope: DownloadScope, done: SyncDone) {
        // With the runtime gone the callback is dropped, which reports a
        // failure.
        drop(self.0.send((scope, done)));
    }
}

async fn run_download(executor: Arc<SyncExecutor>, scope: DownloadScope, done: SyncDone) {
    let scope = match scope {
        DownloadScope::FavoritesAndKeyboard(uid) => SyncScope::FavoritesAndKeyboard(uid),
        DownloadScope::Packs => SyncScope::Packs,
    };
    done(match executor.execute_sync(SyncDirection::Download, &scope).await {
        Ok(SyncExecuteResult::Completed) => SyncOutcome::Completed,
        Ok(SyncExecuteResult::Partial(_)) => SyncOutcome::Partial,
        Ok(SyncExecuteResult::Skipped(_)) => SyncOutcome::Skipped,
        Err(err) => {
            log::warn!("The connect-time download failed: {err}");
            SyncOutcome::Failed
        }
    });
}

enum Record {
    Event(Value),
    Flush(String),
    Snapshot(Value),
    Drained(Reply<()>),
}

/// Takes the records one at a time, in the order they were made.
struct OrderedRecorder(UnboundedSender<Record>);

impl OrderedRecorder {
    fn push(&self, record: Record) {
        if self.0.send(record).is_err() {
            log::warn!("A typing record was dropped: the services have stopped");
        }
    }
}

impl TypingRecorder for OrderedRecorder {
    fn event(&self, event: Value) {
        self.push(Record::Event(event));
    }

    fn flush(&self, uid: &str) {
        self.push(Record::Flush(uid.to_owned()));
    }

    fn keymap_snapshot(&self, snapshot: Value) {
        self.push(Record::Snapshot(snapshot));
    }
}

async fn run_record(recorder: &Recorder, analytics: &Arc<TypingAnalytics>, record: Record) {
    match record {
        Record::Event(event) => {
            if let Err(err) = recorder.ingest(&event).await {
                log::warn!("A typing event could not be recorded: {err}");
            }
        }
        Record::Flush(uid) => recorder.flush_for_uid(&uid).await,
        Record::Snapshot(snapshot) => {
            let analytics = Arc::clone(analytics);
            let saved = tokio::task::spawn_blocking(move || {
                let now = analytics.now_ms();
                save_snapshot_request(analytics.user_data(), &snapshot, || analytics.machine_hash(), now);
            });
            if let Err(err) = saved.await {
                log::warn!("A keymap snapshot could not be saved: {err}");
            }
        }
        Record::Drained(reply) => reply.send(()),
    }
}

/// The records on their way to the analytics.
pub struct Recording(UnboundedSender<Record>);

impl Recording {
    /// Resolves once everything recorded before the call has reached the
    /// analytics.
    pub fn drained(&self) -> Ticket<()> {
        let (reply, result) = ticket();
        // A failed send drops the reply, which the ticket reports.
        drop(self.0.send(Record::Drained(reply)));
        result
    }
}

/// The session's dependencies on `services`. `config` is the one the services
/// were built with, and `device` the process's HID service.
pub fn session_deps(
    services: &Services,
    config: Arc<AppConfigStore>,
    device: Arc<HidService>,
) -> (SessionDeps, Recording) {
    let (download_sender, mut downloads) = unbounded_channel::<(DownloadScope, SyncDone)>();
    let executor = Arc::clone(&services.executor);
    drop(services.spawn(async move {
        while let Some((scope, done)) = downloads.recv().await {
            // Each in a task of its own: a pass may wait for another.
            tokio::spawn(run_download(Arc::clone(&executor), scope, done));
        }
    }));

    let (record_sender, mut records) = unbounded_channel::<Record>();
    let recorder = Arc::clone(&services.recorder);
    let analytics = Arc::clone(&services.analytics);
    drop(services.spawn(async move {
        while let Some(record) = records.recv().await {
            run_record(&recorder, &analytics, record).await;
        }
    }));

    let deps = SessionDeps {
        clock: Arc::new(SystemClock::default()),
        device,
        files: Arc::new(StoreFiles(services.stores.clone())),
        app: Arc::new(ConfigSettings(config)),
        cloud: Arc::new(Cloud(download_sender)),
        recorder: Arc::new(OrderedRecorder(record_sender.clone())),
        sleep: Arc::new(std::thread::sleep),
        queue: KeyQueue::default(),
    };
    (deps, Recording(record_sender))
}

/// Whether cloud sync can run now. To be awaited on the services' runtime
/// ([`Services::spawn`]).
pub async fn sync_readiness(services: Arc<Services>, config: Arc<AppConfigStore>) -> SyncReadiness {
    let auto_sync = ConfigSettings(config).get("autoSync") == Some(Value::Bool(true));
    SyncReadiness {
        loading: false,
        auto_sync,
        authenticated: services.secrets.auth.is_authenticated().await,
        has_password: services.secrets.secrets.retrieve(SecretKind::SyncPassword).await.is_ok(),
    }
}

/// Tells the session what of the services' events concern it.
pub fn forward_event(session: &SessionHandle, event: &Event) {
    if let Event::SyncUnitApplied { sync_unit } = event {
        session.sync_unit_applied(sync_unit.clone());
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use pipette_entry_store::{RandomUuid, WriteLocks};
    use pipette_js_json::Object;
    use pipette_keyboard_stores::SETTINGS_ETAG_ABSENT;
    use pipette_services::{analytics, stores};
    use pipette_typing_analytics::MachineIdentity;
    use pipette_typing_analytics::keymap_snapshots::snapshot_dir;
    use tempfile::TempDir;
    use tokio::runtime::Handle;

    use super::*;
    use crate::settings::{NewFileDefaults, SettingsChange, patch_settings_file, read_settings_values};

    #[test]
    fn a_settings_patch_goes_through_the_store_and_its_etag() {
        let user_data = TempDir::new().unwrap();
        let files = StoreFiles(stores::context(user_data.path(), Arc::new(|_| {})));
        assert_eq!(files.read_settings("0xA1").unwrap().etag, SETTINGS_ETAG_ABSENT);
        let mut patch = Object::new();
        patch.insert("keymapScale", Value::Number(1.5));
        let defaults = NewFileDefaults { keyboard_layout: None, auto_advance: Some(Value::Bool(true)) };
        patch_settings_file(&files, "0xA1", &SettingsChange::Fields(patch.clone()), &defaults, 0).unwrap();
        let saved = read_settings_values(&files, "0xA1").unwrap().unwrap();
        assert_eq!(saved.get("keymapScale"), Some(&Value::Number(1.5)));
        // A write of a text built from an older read is refused.
        let stale = files.write_settings("0xA1", "{}", SETTINGS_ETAG_ABSENT);
        assert_eq!(stale, Ok(WriteOutcome::Conflict));
        files.ensure_dir("0xB2").unwrap();
        assert!(user_data.path().join("sync/keyboards/0xB2").is_dir());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn records_reach_the_analytics_in_order() {
        let user_data = TempDir::new().unwrap();
        let identity =
            MachineIdentity::new(user_data.path(), Arc::new(RandomUuid), Box::new(|| Ok("machine".into())));
        let built = analytics::build(analytics::AnalyticsDeps {
            user_data: user_data.path(),
            identity,
            locks: Arc::new(WriteLocks::new()),
            config: None,
            notify: Arc::new(|_| {}),
            runtime: Handle::current(),
        });
        let (sender, mut records) = unbounded_channel();
        let recorder = Arc::clone(&built.recorder);
        let analytics = Arc::clone(&built.analytics);
        tokio::spawn(async move {
            while let Some(record) = records.recv().await {
                run_record(&recorder, &analytics, record).await;
            }
        });
        let port = OrderedRecorder(sender.clone());
        let event = r#"{"kind":"char","key":"a","ts":1776168000000,"keyboard":{"uid":"0xA1","vendorId":1,"productId":2,"productName":"K"}}"#;
        port.event(pipette_js_json::parse(event).unwrap());
        let snapshot = r#"{"uid":"0xA1","productName":"K","savedAt":1,"layers":1,"matrix":{"rows":1,"cols":1},"keymap":[[["KC_A"]]],"layout":{"keys":[]},"vialProtocol":6}"#;
        port.keymap_snapshot(pipette_js_json::parse(snapshot).unwrap());
        port.flush("0xA1");
        Recording(sender).drained().await.unwrap();

        assert!(!built.recorder.has_pending_work());
        let hash = built.analytics.machine_hash().unwrap();
        let devices = user_data.path().join("sync/keyboards/0xA1/devices");
        assert!(devices.join(&hash).is_dir());
        let snapshots = snapshot_dir(user_data.path(), "0xA1", &hash).unwrap();
        assert_eq!(std::fs::read_dir(snapshots).unwrap().count(), 1);
    }
}
