// SPDX-License-Identifier: GPL-2.0-or-later
//! The typing analytics (crates/pipette-typing-analytics): the analytics
//! service, its recorder, the operations of the Data modal on the data, and
//! the sync lock the resets, deletes and imports hold.
//!
//! The initialization ([`start`]) is the schema migration, the cache rebuild
//! when `sync_state.json` asks for it (a migration that dropped tables
//! commits only with a rebuild that succeeded) and, once it is done, the
//! apply of this device's own deleted ranges, which nothing waits for. The
//! calls on the data wait for the initialization; one that fails is tried
//! again by the next call or flush.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::Duration;

use pipette_active_window::ActiveWindow;
use pipette_app_config::AppConfigStore;
use pipette_entry_store::{Clock, RandomUuid, SystemClock, WriteLocks};
use pipette_js_json::JsString;
use pipette_typing_analytics::fingerprint::OsInfo;
use pipette_typing_analytics::{
    DataOps, FlushTimer, InitializedHook, MachineIdentity, Recorder, RecorderDeps, SyncRuntime,
    TypingAnalytics, rebuild_from_master_files,
};
use tokio::runtime::Handle;

/// The app config key of Monitor App.
const MONITOR_APP_KEY: &str = "typingMonitorAppEnabled";

/// What [`build`] takes.
pub struct AnalyticsDeps<'a> {
    pub user_data: &'a Path,
    /// The machine of the recorded data ([`MachineIdentity::system`]).
    pub identity: MachineIdentity,
    /// The write locks of the stores, under which the deleted-ranges files
    /// are written.
    pub locks: Arc<WriteLocks>,
    /// Where Monitor App is read from; without one it counts as off.
    pub config: Option<Arc<AppConfigStore>>,
    /// Records the sync unit of each changed day.
    pub notify: Arc<dyn Fn(&str) + Send + Sync>,
    pub runtime: Handle,
}

/// The analytics and what works on them.
pub struct Analytics {
    pub analytics: Arc<TypingAnalytics>,
    pub recorder: Arc<Recorder>,
    pub ops: Arc<DataOps>,
    /// The sync lock and the rest of the sync's memory; the sync shares it.
    pub sync_runtime: SyncRuntime,
}

/// Builds the analytics of `deps.user_data`, without initializing them. The
/// recorder's flush chain, a task waiting for something to write, is running
/// when this returns.
pub fn build(deps: AnalyticsDeps<'_>) -> Analytics {
    let clock: Arc<dyn Clock> = Arc::new(SystemClock);
    let analytics = Arc::new(TypingAnalytics::new(
        deps.user_data,
        deps.identity,
        clock.clone(),
        rebuild_from_master_files(clock),
    ));
    let sync_runtime = SyncRuntime::new();
    let recorder = Recorder::new(
        analytics.clone(),
        RecorderDeps {
            ids: Arc::new(RandomUuid),
            os: OsInfo::current(),
            timer: Arc::new(RuntimeTimer(deps.runtime.clone())),
            notify: deps.notify,
            app_name: app_name_source(deps.config),
        },
        &deps.runtime,
    );
    let ops = Arc::new(DataOps::new(recorder.clone(), deps.locks, Arc::new(RandomUuid)));
    analytics.on_initialized(apply_own_deleted_ranges_after_init(
        Arc::downgrade(&ops),
        sync_runtime.clone(),
        deps.runtime,
    ));
    Analytics { analytics, recorder, ops, sync_runtime }
}

/// Starts the initialization of the analytics, without waiting for it. A
/// failure is logged; the next call or flush tries again.
pub fn start(analytics: &Arc<TypingAnalytics>, runtime: &Handle) {
    let analytics = analytics.clone();
    runtime.spawn(async move {
        if let Err(err) = analytics.ready().await {
            log::error!("Failed to initialize typing analytics: {err}");
        }
    });
}

/// Runs the debounced flush on the runtime.
struct RuntimeTimer(Handle);

impl FlushTimer for RuntimeTimer {
    fn schedule(&self, delay: Duration, task: Box<dyn FnOnce() + Send>) {
        self.0.spawn(async move {
            tokio::time::sleep(delay).await;
            task();
        });
    }
}

/// The application in focus: `None` unless Monitor App is on. One lookup is kept
/// for the process's lifetime, so it warns about a failing OS lookup once.
fn app_name_source(config: Option<Arc<AppConfigStore>>) -> Arc<dyn Fn() -> Option<JsString> + Send + Sync> {
    let window = Mutex::new(ActiveWindow::for_current_os());
    Arc::new(move || {
        match config.as_ref()?.get(MONITOR_APP_KEY) {
            Ok(Some(enabled)) if enabled.is_truthy() => {}
            Ok(_) => return None,
            Err(err) => {
                log::warn!("typing-analytics app-name tag failed: {err}");
                return None;
            }
        }
        window.lock().unwrap_or_else(PoisonError::into_inner).app_name()
    })
}

/// What follows each initialization that succeeds: this device's own
/// deleted ranges of every keyboard applied, except to a keyboard a reset
/// holds, without anything waiting for it.
fn apply_own_deleted_ranges_after_init(
    ops: Weak<DataOps>,
    sync_runtime: SyncRuntime,
    runtime: Handle,
) -> InitializedHook {
    Box::new(move || {
        let (ops, sync_runtime) = (ops.clone(), sync_runtime.clone());
        runtime.spawn(async move {
            if let Some(ops) = ops.upgrade() {
                let holds = Arc::new(move |uid: &str| sync_runtime.reset_holds_keyboard(uid));
                ops.apply_own_deleted_ranges_for_all_keyboards(holds).await;
            }
        });
    })
}

#[cfg(test)]
mod tests {
    use pipette_app_config::Value;
    use pipette_typing_analytics::Error;
    use tempfile::TempDir;

    use super::*;

    /// One minute of a keyboard, as a day file holds it.
    const DAY: &str = concat!(
        r#"{"id":"s","kind":"scope","updated_at":1,"payload":{"id":"sc","machineHash":"h","osPlatform":"linux","osRelease":"6.8.0","osArch":"x64","keyboardUid":"0xA1","keyboardVendorId":1,"keyboardProductId":2,"keyboardProductName":"K"}}"#,
        "\n",
        r#"{"id":"m","kind":"minute-stats","updated_at":1,"payload":{"scopeId":"sc","minuteTs":1776124800000,"keystrokes":3,"activeMs":1,"intervalAvgMs":null,"intervalMinMs":null,"intervalP25Ms":null,"intervalP50Ms":null,"intervalP75Ms":null,"intervalMaxMs":null}}"#,
        "\n",
    );

    fn analytics(user_data: &TempDir) -> Arc<TypingAnalytics> {
        let identity =
            MachineIdentity::new(user_data.path(), Arc::new(RandomUuid), Box::new(|| Ok("machine".into())));
        build(AnalyticsDeps {
            user_data: user_data.path(),
            identity,
            locks: Arc::new(WriteLocks::new()),
            config: None,
            notify: Arc::new(|_| {}),
            runtime: Handle::current(),
        })
        .analytics
    }

    #[tokio::test]
    async fn a_new_installation_initializes_with_an_empty_cache() {
        let user_data = TempDir::new().unwrap();
        let ready = analytics(&user_data).ready().await.unwrap();
        let state = pipette_typing_analytics::sync_state::load_sync_state(user_data.path()).unwrap();
        assert_eq!(state.my_device_id.as_str(), Some(ready.machine_hash.as_str()));
    }

    #[tokio::test]
    async fn an_existing_installation_is_rebuilt_from_its_day_files() {
        let user_data = TempDir::new().unwrap();
        let day = user_data.path().join("sync/keyboards/0xA1/devices/h/2026-04-14.jsonl");
        std::fs::create_dir_all(day.parent().unwrap()).unwrap();
        std::fs::write(&day, DAY).unwrap();
        let ready = analytics(&user_data).ready().await.unwrap();
        let minutes = ready.db.call(|db| db.keyboards_with_typing_data().unwrap().len()).await.unwrap();
        assert_eq!(minutes, 1);
        assert!(pipette_typing_analytics::sync_state::sync_state_path(user_data.path()).exists());
    }

    #[tokio::test]
    async fn a_database_that_cannot_be_opened_fails_and_leaves_the_state_unwritten() {
        let user_data = TempDir::new().unwrap();
        std::fs::create_dir_all(user_data.path().join("local/typing-analytics.db")).unwrap();
        let failed = analytics(&user_data).ready().await.err().unwrap();
        assert!(matches!(*failed, Error::Db(_)));
        assert!(!pipette_typing_analytics::sync_state::sync_state_path(user_data.path()).exists());
    }

    #[test]
    fn monitor_app_off_or_without_a_config_names_no_application() {
        let user_data = TempDir::new().unwrap();
        assert_eq!(app_name_source(None)(), None);
        let config = Arc::new(AppConfigStore::open(user_data.path()));
        config.set(MONITOR_APP_KEY, Value::Bool(false)).unwrap();
        assert_eq!(app_name_source(Some(config))(), None);
    }
}
