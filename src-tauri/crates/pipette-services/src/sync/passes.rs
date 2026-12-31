// SPDX-License-Identifier: GPL-2.0-or-later
//! The sync passes and what runs them: the unit sync, the automatic triggers
//! (`pipette_sync::triggers`), the executor of the passes a user asks for,
//! and the typing analytics on Drive; with what the passes report
//! ([`Event::SyncProgress`], [`Event::SyncUnitApplied`] and the pack lists'
//! own events).
//!
//! There is one [`UnitSync`] per process: every entry point that syncs a
//! unit goes through it, so its `sync:` and `upload:` locks serialize them.

use std::sync::Arc;

use pipette_app_config::AppConfigStore;
use pipette_keyboard_stores::StoreContext;
use pipette_sync::analytics::{AnalyticsSync, AnalyticsSyncDeps};
use pipette_sync::codec::EnvelopeCrypto;
use pipette_sync::dispatch::{UnitSync, UnitSyncDeps};
use pipette_sync::execute::{ExecuteDeps, PassAccount, SYNC_CONCURRENCY, SyncExecutor};
use pipette_sync::merge::{MergeEvents, PackKind};
use pipette_sync::meta_backfill::StoreMetaBackfill;
use pipette_sync::preflight::Preflight;
use pipette_sync::triggers::{SyncTriggers, TriggerDeps};
use pipette_sync::typing_remote::RemoteTyping;
use pipette_sync_pending::PendingStore;
use pipette_sync_runtime::SyncProgress;
use pipette_typing_analytics::DataOps;
use tokio::runtime::Handle;

use crate::events::{Event, EventSink};

/// The merges' reports as events.
struct Merges(Arc<dyn EventSink>);

impl MergeEvents for Merges {
    fn unit_applied(&self, unit: &str) {
        self.0.emit(Event::SyncUnitApplied { sync_unit: unit.to_owned() });
    }

    fn pack_changed(&self, kind: PackKind) {
        self.0.emit(match kind {
            PackKind::I18n => Event::I18nPackChanged,
            PackKind::Theme => Event::ThemePackChanged,
        });
    }
}

/// `Boolean(config.autoSync)` of the stored config; off when it cannot be
/// read. Later values come from [`follow_auto_sync`].
pub fn stored_auto_sync(config: &AppConfigStore) -> bool {
    match config.get("autoSync") {
        Ok(value) => value.as_ref().is_some_and(pipette_app_config::Value::is_truthy),
        Err(err) => {
            log::error!("[sync] failed to read autoSync: {err}");
            false
        }
    }
}

/// The following of `autoSync` ([`follow_auto_sync`]); dropping it ends it.
#[must_use = "autoSync is followed only while this lives"]
pub struct AutoSyncFollower {
    _alive: Arc<()>,
}

/// Turns the triggers' auto sync on and off as `autoSync` of the config
/// changes, while the returned value lives. Each change the config tells its
/// listeners counts (`AppConfigStore::subscribe`).
pub fn follow_auto_sync(config: &AppConfigStore, triggers: &Arc<SyncTriggers>) -> AutoSyncFollower {
    // The other parts keep the triggers alive, so the following has a mark of
    // its own.
    let alive = Arc::new(());
    let (following, triggers) = (Arc::downgrade(&alive), Arc::downgrade(triggers));
    // Runs under the config's lock: the triggers keep the value they are
    // told and never read the config.
    config.subscribe(move |key, value| {
        if key == "autoSync"
            && following.upgrade().is_some()
            && let Some(triggers) = triggers.upgrade()
        {
            triggers.set_auto_sync(value.is_truthy());
        }
    });
    AutoSyncFollower { _alive: alive }
}

/// What [`build`] takes.
pub struct PassDeps {
    /// The preflight whose Drive and sync runtime the passes use.
    pub preflight: Arc<Preflight>,
    pub stores: StoreContext,
    pub ops: Arc<DataOps>,
    pub pending: PendingStore,
    /// The account the passes run for.
    pub account: Arc<dyn PassAccount>,
    /// Whether auto sync is on at the start.
    pub auto_sync: bool,
    pub events: Arc<dyn EventSink>,
    /// Where the triggers' timers and the passes they start run.
    pub runtime: Handle,
}

pub struct Passes {
    pub units: Arc<UnitSync>,
    /// Built here, not started: `SyncTriggers::start` does that.
    pub triggers: Arc<SyncTriggers>,
    pub executor: Arc<SyncExecutor>,
}

/// Builds the unit sync, the triggers and the executor on the preflight's
/// Drive. The progress of every pass, the preflight's blocked reports
/// included, is sent to the events from here on.
pub fn build(deps: PassDeps) -> Passes {
    let PassDeps { preflight, stores, ops, pending, account, auto_sync, events, runtime } = deps;
    let sync_runtime = preflight.runtime().clone();
    let merges: Arc<dyn MergeEvents> = Arc::new(Merges(Arc::clone(&events)));
    let units = Arc::new(UnitSync::new(UnitSyncDeps {
        drive: preflight.drive().clone(),
        runtime: sync_runtime.clone(),
        ctx: stores.clone(),
        ops,
        events: Arc::clone(&merges),
        codec: Arc::new(EnvelopeCrypto),
    }));
    let backfill = StoreMetaBackfill { ctx: stores, drive: preflight.drive().clone(), events: merges };
    let triggers = Arc::new(SyncTriggers::new(TriggerDeps {
        preflight: Arc::clone(&preflight),
        units: Arc::clone(&units),
        pending: pending.clone(),
        account: Arc::clone(&account),
        auto_sync,
        now_ms: Arc::new(|| u64::try_from(pipette_time::now_ms()).unwrap_or(0)),
        handle: runtime,
        concurrency: SYNC_CONCURRENCY,
    }));
    let executor = SyncExecutor::new(ExecuteDeps {
        preflight,
        units: Arc::clone(&units),
        pending,
        account,
        backfill: Arc::new(backfill),
        hooks: triggers.clone(),
    });
    sync_runtime.progress().set(move |progress: &SyncProgress| {
        events.emit(Event::SyncProgress(progress.clone()));
    });
    Passes { units, triggers, executor: Arc::new(executor) }
}

/// The Analyze sync and the reads of other devices' days on Drive, on the
/// passes' unit sync (so they share its locks) and hooks.
pub fn typing_on_drive(
    preflight: &Arc<Preflight>,
    units: &Arc<UnitSync>,
    executor: &Arc<SyncExecutor>,
) -> (Arc<AnalyticsSync>, Arc<RemoteTyping>) {
    let analytics = AnalyticsSync::new(AnalyticsSyncDeps {
        preflight: Arc::clone(preflight),
        units: Arc::clone(units),
        hooks: Arc::clone(executor.hooks()),
    });
    let remote = RemoteTyping::new(Arc::clone(preflight), Arc::clone(units));
    (Arc::new(analytics), Arc::new(remote))
}
