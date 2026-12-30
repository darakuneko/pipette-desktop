// SPDX-License-Identifier: GPL-2.0-or-later
//! The Hub of the app: its destination (`pipette_hub::HubDestination`),
//! settled once at launch, the client the requests go through and the
//! Hub JWT of this process, forgotten whenever the Google sign-in changes.
//! The Hub's background work, the startup update of the Hub-linked
//! language packs, starts only after the destination is settled, and not at
//! all when an e2e run's destination is blocked.

use std::sync::{Arc, Mutex, PoisonError, Weak};

use pipette_entry_store::Entry;
use pipette_google_auth::GoogleAuth;
use pipette_hub::startup_sync::{self, StartupPacks, StartupSyncOutcome, StartupSyncResult};
use pipette_hub::token::HubToken;
use pipette_hub::{BoxFuture, HubDestination, HubHttp, HubRequesters, IdTokenSource, SystemTiming};
use pipette_keyboard_stores::StoreContext;
use pipette_pack_stores::i18n::SavePackInput;
use tokio::runtime::Handle;
use zeroize::Zeroizing;

use crate::events::{Event, EventSink};

/// The Hub the requests go to.
pub struct Hub {
    destination: HubDestination,
    http: HubHttp,
    token: Arc<HubToken>,
    /// What the last finished startup update of the language packs did.
    startup_sync: Mutex<Option<StartupSyncResult>>,
}

impl Hub {
    pub fn new(
        destination: HubDestination,
        requesters: HubRequesters,
        id_tokens: Arc<dyn IdTokenSource>,
    ) -> Self {
        let http = HubHttp::new(destination.base.clone(), requesters, Arc::new(SystemTiming));
        let token = Arc::new(HubToken::new(http.clone(), id_tokens));
        Self { destination, http, token, startup_sync: Mutex::new(None) }
    }

    pub fn destination(&self) -> &HubDestination {
        &self.destination
    }

    pub fn http(&self) -> &HubHttp {
        &self.http
    }

    /// The Hub JWT and the requests that need it.
    pub fn token(&self) -> &HubToken {
        &self.token
    }

    /// Whether the Hub's background work may start: not in an e2e run
    /// whose Hub is not on the loopback interface.
    pub fn background_allowed(&self) -> bool {
        !self.destination().blocked
    }

    /// What the last startup update of the language packs that ran to its
    /// end did; `None` before one has.
    pub fn startup_sync_result(&self) -> Option<StartupSyncResult> {
        self.startup_sync.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

/// The Google id_token of the sync's sign-in.
struct GoogleIdTokens(Arc<GoogleAuth>);

impl IdTokenSource for GoogleIdTokens {
    fn id_token(&self) -> BoxFuture<'_, Option<Zeroizing<String>>> {
        Box::pin(self.0.id_token())
    }
}

/// The id_tokens of the sync's sign-in.
pub fn google_id_tokens(auth: Arc<GoogleAuth>) -> Arc<dyn IdTokenSource> {
    Arc::new(GoogleIdTokens(auth))
}

/// A Hub on `destination` through `requesters`, exchanging the `id_tokens`
/// for its JWT, which is forgotten whenever the stored sign-in of `auth`
/// changes: a sign-in, a sign-out, and the Reset Local Data that signs out.
/// The sign-in tells this after it stored the new tokens or removed them,
/// inside the account switch.
pub fn build(
    destination: HubDestination,
    requesters: HubRequesters,
    id_tokens: Arc<dyn IdTokenSource>,
    auth: Option<&GoogleAuth>,
) -> Arc<Hub> {
    let hub = Arc::new(Hub::new(destination, requesters, id_tokens));
    if let Some(auth) = auth {
        // Weak: the sign-in outlives nothing here.
        let weak: Weak<HubToken> = Arc::downgrade(&hub.token);
        auth.on_account_changed(move || {
            if let Some(token) = weak.upgrade() {
                token.clear();
            }
        });
    }
    hub
}

/// The Hub of this process: its destination settled from the environment,
/// its requests sent with `user_agent`, its token exchanged for the id_token
/// of `auth`. No Hub request leaves before the destination is checked.
pub fn system(user_agent: &str, auth: &Arc<GoogleAuth>) -> Arc<Hub> {
    let destination = HubDestination::from_process_env(cfg!(feature = "dev-tools"));
    let requesters = destination.requesters(user_agent);
    let hub = build(destination, requesters, google_id_tokens(Arc::clone(auth)), Some(auth));
    if !hub.background_allowed() {
        log::warn!(
            "[hub] PIPETTE_E2E=1 without a Hub on the loopback interface: every Hub request is refused and no \
             Hub work runs in the background"
        );
    }
    hub
}

/// The language pack store of the startup update, read and written on a
/// blocking-task thread, as every store write.
struct BlockingPacks {
    stores: StoreContext,
    runtime: Handle,
}

impl StartupPacks for BlockingPacks {
    fn list_metas(&self) -> BoxFuture<'_, Result<Vec<Entry>, String>> {
        let stores = self.stores.clone();
        Box::pin(async move {
            self.runtime
                .spawn_blocking(move || pipette_pack_stores::i18n::list_metas(&stores))
                .await
                .map_err(|err| err.to_string())?
                .map_err(|err| format!("Error: {}", err.message))
        })
    }

    fn save_pack(&self, input: SavePackInput) -> BoxFuture<'_, Result<(), String>> {
        let stores = self.stores.clone();
        Box::pin(async move {
            self.runtime
                .spawn_blocking(move || pipette_pack_stores::i18n::save_pack(&stores, input))
                .await
                .map_err(|err| err.to_string())?
                .map(|_| ())
                .map_err(|err| err.message)
        })
    }
}

/// Runs the startup update of the Hub-linked language packs once: logs
/// what it did, sends [`Event::I18nPackChanged`] when a pack changed, and
/// records the counts. The pass stops at a save boundary once `quitting`
/// answers true; a stopped pass reports nothing and records nothing.
pub async fn run_startup_sync(
    hub: &Hub,
    stores: StoreContext,
    runtime: Handle,
    events: &dyn EventSink,
    quitting: &(dyn Fn() -> bool + Send + Sync),
) -> StartupSyncOutcome {
    let packs = BlockingPacks { stores, runtime };
    let outcome = startup_sync::run(hub.http(), &packs, &quitting).await;
    for (level, message) in outcome.report() {
        log::log!(level, "{message}");
    }
    if outcome.changed() {
        events.emit(Event::I18nPackChanged);
    }
    if !outcome.stopped {
        *hub.startup_sync.lock().unwrap_or_else(PoisonError::into_inner) = Some(outcome.result.clone());
    }
    outcome
}

/// Starts the Hub's background work on `runtime` without waiting for it:
/// the startup update of the Hub-linked language packs, not in an e2e run
/// whose Hub is blocked. The quit does not wait for it.
pub fn start_background(
    hub: Arc<Hub>,
    stores: StoreContext,
    runtime: &Handle,
    events: Arc<dyn EventSink>,
    quitting: Arc<dyn Fn() -> bool + Send + Sync>,
) {
    if !hub.background_allowed() {
        return;
    }
    let for_packs = runtime.clone();
    runtime.spawn(async move {
        run_startup_sync(&hub, stores, for_packs, &*events, &*quitting).await;
    });
}

#[cfg(test)]
mod tests {
    use pipette_net::{HttpError, HttpRequest, HttpRequester};

    use super::*;

    fn destination(vars: &'static [(&'static str, &'static str)], dev_tools: bool) -> HubDestination {
        HubDestination::resolve(dev_tools, &|name| {
            vars.iter().find(|(key, _)| *key == name).map(|(_, value)| (*value).to_owned())
        })
    }

    fn refused() -> HubRequesters {
        let refuse: Arc<dyn HttpRequester> =
            Arc::new(|_: HttpRequest| Err(HttpError::Refused("test".to_owned())));
        HubRequesters::single(refuse)
    }

    fn signed_out() -> Arc<dyn IdTokenSource> {
        Arc::new(|| None::<String>)
    }

    #[test]
    fn an_e2e_run_without_a_loopback_hub_starts_no_background_work() {
        for vars in [
            &[("PIPETTE_E2E", "1")][..],
            &[("PIPETTE_E2E", "1"), ("PIPETTE_HUB_URL", "https://example.com")][..],
            &[("PIPETTE_E2E", "1"), ("PIPETTE_HUB_URL", "")][..],
        ] {
            let hub = Hub::new(destination(vars, true), refused(), signed_out());
            assert!(!hub.background_allowed(), "{vars:?}");
        }
        let looped = Hub::new(
            destination(&[("PIPETTE_E2E", "1"), ("PIPETTE_HUB_URL", "http://127.0.0.1:9")], true),
            refused(),
            signed_out(),
        );
        assert!(looped.background_allowed());
        assert_eq!(looped.http().base(), "http://127.0.0.1:9");
        // Outside an e2e run the destination is the real Hub.
        let normal = Hub::new(destination(&[], false), refused(), signed_out());
        assert!(normal.background_allowed());
        assert_eq!(normal.http().base(), pipette_net::HUB_API_DEFAULT);
    }
}
