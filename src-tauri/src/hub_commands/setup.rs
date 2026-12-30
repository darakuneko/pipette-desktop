// SPDX-License-Identifier: GPL-2.0-or-later
//! The Hub the services build (`pipette_services::hub`) as the app's
//! commands see it. Its background work is started by
//! `Services::start_hub_background`.

#[cfg(test)]
use std::sync::Arc;

#[cfg(any(test, feature = "dev-tools"))]
use pipette_keyboard_stores::StoreContext;
#[cfg(test)]
use tauri::Manager;
#[cfg(any(test, feature = "dev-tools"))]
use tauri::{AppHandle, Runtime};

#[cfg(any(test, feature = "dev-tools"))]
use crate::events;

pub use pipette_services::hub::Hub;

/// `pipette_services::hub::run_startup_sync` with the app's events and quit:
/// a changed pack is sent as `i18n-pack:changed` to every window.
#[cfg(any(test, feature = "dev-tools"))]
pub async fn run_startup_sync<R: Runtime>(
    app: &AppHandle<R>,
    hub: &Hub,
    stores: StoreContext,
) -> pipette_hub::startup_sync::StartupSyncOutcome {
    let runtime = tauri::async_runtime::handle().inner().clone();
    let quitting = || crate::lifecycle::is_quitting(app);
    pipette_services::hub::run_startup_sync(hub, stores, runtime, &*events::sink(app), &quitting).await
}

/// Manages a Hub on `destination` through `requesters`, exchanging the
/// `id_tokens` for its JWT, which is forgotten when the sign-in of the
/// managed sync changes, for the tests.
#[cfg(test)]
pub fn manage_with<R: Runtime>(
    app: &AppHandle<R>,
    destination: pipette_hub::HubDestination,
    requesters: pipette_hub::HubRequesters,
    id_tokens: Arc<dyn pipette_hub::IdTokenSource>,
) -> Arc<Hub> {
    let sync = app.try_state::<crate::sync_commands::SyncSecrets>();
    let auth = sync.as_ref().map(|sync| &*sync.auth);
    let hub = pipette_services::hub::build(destination, requesters, id_tokens, auth);
    app.manage(Arc::clone(&hub));
    hub
}

/// [`manage_with`] for the tests: the production Hub's address with every
/// request failing as offline, so nothing is sent anywhere, and the sync's
/// sign-in when it is managed.
#[cfg(test)]
pub fn manage_for_tests<R: Runtime>(app: &AppHandle<R>) -> Arc<Hub> {
    use pipette_net::{HttpError, HttpRequest, HttpRequester};
    let destination = pipette_hub::HubDestination::resolve(false, &|_| None);
    let offline: Arc<dyn HttpRequester> =
        Arc::new(|_: HttpRequest| Err(HttpError::Network("offline".to_owned())));
    let id_tokens: Arc<dyn pipette_hub::IdTokenSource> =
        match app.try_state::<crate::sync_commands::SyncSecrets>() {
            Some(sync) => pipette_services::hub::google_id_tokens(Arc::clone(&sync.auth)),
            None => Arc::new(|| None::<String>),
        };
    manage_with(app, destination, pipette_hub::HubRequesters::single(offline), id_tokens)
}

#[cfg(test)]
mod tests {
    use pipette_hub::{HubDestination, HubRequesters};

    use super::*;

    fn destination(vars: &'static [(&'static str, &'static str)], dev_tools: bool) -> HubDestination {
        HubDestination::resolve(dev_tools, &|name| {
            vars.iter().find(|(key, _)| *key == name).map(|(_, value)| (*value).to_owned())
        })
    }

    mod startup_sync {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::time::Duration;

        use pipette_hub::IdTokenSource;
        use pipette_hub::fake::FakeHub;
        use pipette_hub::packs::{self, PackKind};
        use pipette_js_json::{JsString, parse};
        use pipette_pack_stores::Cached;
        use pipette_pack_stores::i18n::SavePackInput;
        use tauri::Listener;
        use tauri::test::{MockRuntime, mock_app};

        use super::*;
        use crate::events::I18N_PACK_CHANGED;

        const LOOPBACK: &[(&str, &str)] = &[("PIPETTE_HUB_URL", "http://127.0.0.1:9")];

        /// An app with the stores on `user_data` and a Hub on a fake one.
        fn app(user_data: &std::path::Path) -> (tauri::App<MockRuntime>, Arc<Hub>) {
            let fake = Arc::new(FakeHub::new());
            fake.set_user("alice@example.com", Some("Alice"), None);
            let app = mock_app();
            crate::store_commands::keyboard_data::manage(app.handle(), user_data);
            let id_tokens: Arc<dyn IdTokenSource> = Arc::new(|| Some("test:alice@example.com".to_owned()));
            let hub = manage_with(
                app.handle(),
                destination(LOOPBACK, true),
                HubRequesters::single(fake),
                id_tokens,
            );
            (app, hub)
        }

        /// A local pack linked to a post on the Hub, with a Hub time the Hub
        /// does not have.
        async fn stale_pack(app: &tauri::App<MockRuntime>, hub: &Hub) {
            let stores = app.state::<StoreContext>().inner().clone();
            let pack = parse(r#"{"name":"Japanese","version":"1.2.0","common":{"save":"保存"}}"#).unwrap();
            let input =
                SavePackInput { id: Some("pack-ja".into()), pack: Some(pack.clone()), ..Default::default() };
            pipette_pack_stores::i18n::save_pack(&stores, input).unwrap();
            let mut params = pipette_js_json::Object::new();
            params.insert("entryId", "pack-ja".into());
            params.insert("pack", pack);
            packs::upload(
                hub.token(),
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
            pipette_pack_stores::i18n::set_hub_post_id(
                &stores,
                &"pack-ja".into(),
                Some(&post),
                Cached::Keep,
                stale,
            )
            .unwrap();
        }

        fn changes(app: &tauri::App<MockRuntime>) -> Arc<AtomicUsize> {
            let count = Arc::new(AtomicUsize::new(0));
            let counted = Arc::clone(&count);
            app.listen_any(I18N_PACK_CHANGED, move |_| {
                counted.fetch_add(1, Ordering::SeqCst);
            });
            count
        }

        #[tokio::test]
        async fn a_quit_stops_the_update_before_it_saves() {
            let user_data = tempfile::tempdir().unwrap();
            let (app, hub) = app(user_data.path());
            stale_pack(&app, &hub).await;
            let changed = changes(&app);
            let before = std::fs::read_to_string(user_data.path().join("sync/i18n/index.json")).unwrap();
            crate::lifecycle::start_quitting_for_tests(app.handle());

            let stores = app.state::<StoreContext>().inner().clone();
            let outcome = run_startup_sync(app.handle(), &hub, stores).await;
            assert!(outcome.stopped);
            assert!(hub.startup_sync_result().is_none());
            let after = std::fs::read_to_string(user_data.path().join("sync/i18n/index.json")).unwrap();
            assert_eq!(before, after);
            tokio::time::sleep(Duration::from_millis(100)).await;
            assert_eq!(changed.load(Ordering::SeqCst), 0);
        }
    }
}
