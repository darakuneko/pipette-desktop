// SPDX-License-Identifier: GPL-2.0-or-later
//! The application's services: the state the user interface's calls work on,
//! and the code that builds and drives it. Nothing here knows a window or a
//! UI toolkit: events go to an [`EventSink`], async work runs on the Tokio
//! runtime [`Handle`] the shell passes in, and what only a shell can do
//! (opening a browser, file dialogs, the quit sequence) stays with it.
//!
//! [`Services::new`] builds everything and starts no task;
//! [`Services::start`] starts the background work, and
//! [`Services::start_hub_background`] the Hub's once the shell is up. A
//! shell calls them in that order.
//!
//! Each part also has its own builder, taking what it needs as arguments,
//! for a caller that needs only some of them (a test).

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};

use pipette_app_config::AppConfigStore;
use pipette_drive::DriveApi;
use pipette_entry_store::RandomUuid;
use pipette_google_auth::{AuthConfig, GoogleAuth};
use pipette_keyboard_stores::{StoreContext, TypingTextStore};
use pipette_net::Http;
use pipette_secret_store::Keystore;
use pipette_sync::analytics::AnalyticsSync;
use pipette_sync::dispatch::UnitSync;
use pipette_sync::execute::{PassAccount, SyncExecutor};
use pipette_sync::password::change::PasswordChange;
use pipette_sync::preflight::Preflight;
use pipette_sync::reset::Resets;
use pipette_sync::triggers::SyncTriggers;
use pipette_sync::typing_remote::RemoteTyping;
use pipette_sync_pending::PendingStore;
use pipette_typing_analytics::{DataOps, MachineIdentity, Recorder, SyncRuntime, TypingAnalytics};
use pipette_typing_datasets::LanguageStore;
use tokio::runtime::Handle;

use crate::events::EventSink;
use crate::hub::Hub;
use crate::sync::{PendingAdoption, SyncSecrets};

pub mod analytics;
pub mod e2e_run;
pub mod events;
pub mod hub;
pub mod pending;
pub mod stores;
pub mod sync;
pub mod typing_datasets;

#[cfg(test)]
mod tests;

/// Whether this build reads what builds with the development tools read
/// (the `dev-tools` feature).
pub const DEV_TOOLS: bool = cfg!(feature = "dev-tools");

/// Whether the shell's quit sequence has started.
pub type Quitting = Arc<dyn Fn() -> bool + Send + Sync>;

/// What the shell brings to [`Services::new`].
pub struct ServicesDeps {
    /// The userData directory, the root of all that is kept on disk.
    pub user_data: PathBuf,
    /// The app's version, sent in the user agent of the Google and Hub
    /// requests.
    pub app_version: String,
    /// Where every task and timer of the services runs.
    pub runtime: Handle,
    pub events: Arc<dyn EventSink>,
    /// The app config, open for the whole process.
    pub config: Arc<AppConfigStore>,
    /// The client of the word list and dataset requests.
    pub http: Http,
    pub quitting: Quitting,
}

/// The services of one process; there is one per userData directory. The
/// parts are shared: a clone of one works on the same state.
pub struct Services {
    pub pending: PendingStore,
    pub secrets: SyncSecrets,
    pub datasets: LanguageStore,
    pub stores: StoreContext,
    pub typing_texts: TypingTextStore,
    /// The sync lock and the rest of the sync's memory.
    pub sync_runtime: SyncRuntime,
    pub analytics: Arc<TypingAnalytics>,
    pub recorder: Arc<Recorder>,
    pub data_ops: Arc<DataOps>,
    pub preflight: Arc<Preflight>,
    pub units: Arc<UnitSync>,
    pub triggers: Arc<SyncTriggers>,
    pub executor: Arc<SyncExecutor>,
    pub analytics_sync: Arc<AnalyticsSync>,
    pub remote_typing: Arc<RemoteTyping>,
    pub password_change: Arc<PasswordChange>,
    pub resets: Arc<Resets>,
    pub hub: Arc<Hub>,
    runtime: Handle,
    events: Arc<dyn EventSink>,
    quitting: Quitting,
    /// Taken by [`Services::start`].
    adoption: Mutex<Option<PendingAdoption>>,
}

/// A part built once the sync's sign-in exists.
type WithAuth<T> = Box<dyn FnOnce(&Arc<GoogleAuth>) -> T>;

/// What reaches outside the process or names this machine; the tests of the
/// assembly replace it.
struct Backends {
    keystore: Arc<dyn Keystore>,
    auth: AuthConfig,
    drive: WithAuth<Arc<dyn DriveApi>>,
    identity: MachineIdentity,
    hub: WithAuth<Arc<Hub>>,
}

impl Backends {
    /// This build's on this machine.
    fn system(deps: &ServicesDeps) -> Self {
        let user_agent = format!("Pipette/{}", deps.app_version);
        let (drive_agent, hub_agent) = (user_agent.clone(), user_agent.clone());
        Self {
            keystore: sync::system_keystore(&deps.user_data),
            auth: sync::system_auth_config(user_agent),
            drive: Box::new(move |auth| sync::preflight::system_drive(auth, drive_agent)),
            identity: MachineIdentity::system(&deps.user_data, Arc::new(RandomUuid)),
            hub: Box::new(move |auth| hub::system(&hub_agent, auth)),
        }
    }
}

impl Services {
    /// Builds the services of `deps`, starting no task.
    pub fn new(deps: ServicesDeps) -> Self {
        let backends = Backends::system(&deps);
        Self::assemble(deps, backends)
    }

    /// The one order of construction. Each step needs only what the steps
    /// above it built:
    ///
    /// 1. The pending units are restored before anything can change them.
    /// 2. The sync's secrets and sign-in, which the preflight, the passes
    ///    and the Hub use.
    /// 3. The typing datasets.
    /// 4. The stores, with the one set of write locks of the process. A
    ///    change reaches the triggers once step 7 built them, and is only
    ///    recorded as pending before that.
    /// 5. The typing analytics, which write under the stores' locks and own
    ///    the sync runtime (the sync lock) every later sync part shares.
    /// 6. The preflight, which owns the Drive client.
    /// 7. The one unit sync, the triggers and the executor, on the
    ///    preflight's Drive.
    /// 8. The analytics on Drive, sharing the unit sync and the triggers.
    /// 9. The handover of the pending units to their account.
    /// 10. The password change.
    /// 11. The resets, which reach every part above.
    /// 12. The Hub, its destination settled before any Hub request.
    ///
    /// The sign-in tells its account listeners in the order they were added:
    /// the preflight forgets its caches (6), the handover counts the change
    /// (9), the Hub forgets its token (12).
    fn assemble(deps: ServicesDeps, backends: Backends) -> Self {
        let ServicesDeps { user_data, app_version: _, runtime, events, config, http, quitting } = deps;
        let pending = pending::restore(&user_data, runtime.clone(), Arc::clone(&events));
        let secrets = SyncSecrets::new(&user_data, backends.keystore, backends.auth);
        let datasets = typing_datasets::build(&user_data, http);

        let late_triggers: Arc<OnceLock<Weak<SyncTriggers>>> = Arc::new(OnceLock::new());
        let notify: Arc<dyn Fn(&str) + Send + Sync> = {
            let (late, pending) = (Arc::clone(&late_triggers), pending.clone());
            Arc::new(move |unit: &str| match late.get().and_then(Weak::upgrade) {
                Some(triggers) => triggers.notify_change(unit),
                None => pending.notify_change(unit),
            })
        };
        let stores = stores::context(&user_data, Arc::clone(&notify));
        let typing_texts = TypingTextStore::default();

        let analytics::Analytics { analytics, recorder, ops: data_ops, sync_runtime } =
            analytics::build(analytics::AnalyticsDeps {
                user_data: &user_data,
                identity: backends.identity,
                locks: stores.shared_locks(),
                config: Some(Arc::clone(&config)),
                notify,
                runtime: runtime.clone(),
            });

        let preflight = sync::preflight::build(
            &secrets,
            sync_runtime.clone(),
            (backends.drive)(&secrets.auth),
            Arc::clone(&events),
            runtime.clone(),
        );
        let account: Arc<dyn PassAccount> = Arc::clone(&secrets.auth) as _;
        let sync::passes::Passes { units, triggers, executor } =
            sync::passes::build(sync::passes::PassDeps {
                preflight: Arc::clone(&preflight),
                stores: stores.clone(),
                ops: Arc::clone(&data_ops),
                pending: pending.clone(),
                account,
                auto_sync: sync::passes::stored_auto_sync(&config),
                events: Arc::clone(&events),
                runtime: runtime.clone(),
            });
        // Set once, here.
        let _ = late_triggers.set(Arc::downgrade(&triggers));
        let (analytics_sync, remote_typing) = sync::passes::typing_on_drive(&preflight, &units, &executor);

        let adoption = PendingAdoption::new(sync_runtime.clone(), pending.clone(), &secrets.auth);
        let password_change = sync::password_change::build(
            Arc::clone(&preflight),
            Arc::clone(&secrets.secrets),
            Arc::clone(&data_ops),
        );
        let resets = sync::reset::build(sync::reset::ResetServices {
            preflight: Arc::clone(&preflight),
            pending: pending.clone(),
            stores: stores.clone(),
            ops: Arc::clone(&data_ops),
            sync: secrets.clone(),
            triggers: Arc::clone(&triggers),
            config,
        });
        let hub = (backends.hub)(&secrets.auth);

        Self {
            pending,
            secrets,
            datasets,
            stores,
            typing_texts,
            sync_runtime,
            analytics,
            recorder,
            data_ops,
            preflight,
            units,
            triggers,
            executor,
            analytics_sync,
            remote_typing,
            password_change,
            resets,
            hub,
            runtime,
            events,
            quitting,
            adoption: Mutex::new(Some(adoption)),
        }
    }

    /// Starts the background work, without waiting for any of it: the move of
    /// the legacy word list downloads, the first sync-format check, the
    /// handover of the pending units, the recovery of an unfinished password
    /// change, the automatic sync triggers and the initialization of the
    /// typing analytics. Only the first call does anything.
    pub fn start(&self) {
        let Some(adoption) = self.adoption.lock().unwrap_or_else(PoisonError::into_inner).take() else {
            return;
        };
        typing_datasets::start_migration(&self.datasets, &self.runtime);
        sync::preflight::check_at_startup(&self.preflight, &self.runtime);
        adoption.start(&self.runtime);
        sync::password_change::recover_at_startup(&self.password_change, &self.runtime);
        self.triggers.start();
        analytics::start(&self.analytics, &self.runtime);
    }

    /// Starts the Hub's background work ([`hub::start_background`]). The
    /// shell calls it once its quit can be asked about.
    pub fn start_hub_background(&self) {
        hub::start_background(
            Arc::clone(&self.hub),
            self.stores.clone(),
            &self.runtime,
            Arc::clone(&self.events),
            Arc::clone(&self.quitting),
        );
    }
}
