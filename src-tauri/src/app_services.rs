// SPDX-License-Identifier: GPL-2.0-or-later
//! The services of the app (crates/pipette-services) on this Tauri app: what
//! they take from it, and they and their parts managed for the commands.

use std::path::Path;
use std::sync::Arc;

use pipette_net::Http;
use pipette_services::owner::{OtherDirectory, UserDataLock};
use pipette_services::{Services, ServicesDeps};
use tauri::{AppHandle, Manager, Runtime};

use crate::app_config::AppConfig;
use crate::events;

/// Builds the services of `user_data` and manages them, for the whole run,
/// and each part for the commands. No background work starts:
/// `Services::start` does that. The app config and the HTTP client
/// (dev_commands.rs) must be managed already, and `lock` must be on
/// `user_data`.
pub fn manage<R: Runtime>(
    app: &AppHandle<R>,
    user_data: &Path,
    lock: UserDataLock,
) -> Result<Arc<Services>, OtherDirectory> {
    let services = Arc::new(Services::new(ServicesDeps {
        user_data: user_data.to_path_buf(),
        lock,
        app_version: app.package_info().version.to_string(),
        runtime: tauri::async_runtime::handle().inner().clone(),
        events: events::sink(app),
        config: Arc::clone(app.state::<AppConfig>().inner()),
        http: app.state::<Http>().inner().clone(),
    })?);
    app.manage(Arc::clone(&services));
    app.manage(services.pending.clone());
    app.manage(services.secrets.clone());
    app.manage(services.datasets.clone());
    app.manage(services.stores.clone());
    app.manage(services.typing_texts.clone());
    app.manage(services.sync_runtime.clone());
    app.manage(Arc::clone(&services.recorder));
    app.manage(Arc::clone(&services.data_ops));
    app.manage(Arc::clone(&services.analytics));
    app.manage(Arc::clone(&services.preflight));
    app.manage(Arc::clone(&services.triggers));
    app.manage(Arc::clone(&services.units));
    app.manage(Arc::clone(&services.executor));
    app.manage(Arc::clone(&services.analytics_sync));
    app.manage(Arc::clone(&services.remote_typing));
    app.manage(Arc::clone(&services.password_change));
    app.manage(Arc::clone(&services.resets));
    app.manage(services.account.clone());
    app.manage(Arc::clone(&services.hub));
    Ok(services)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use pipette_app_config::AppConfigStore;
    use tauri::test::mock_app;

    use super::*;

    /// Every state a command reads is managed by [`manage`], which the
    /// other tests' apps do not go through. Nothing is started, so nothing
    /// reaches the network or the key store. The services stay managed when
    /// the caller lets go of them, or their automatic sync would stop.
    #[test]
    fn every_part_of_the_services_is_managed() {
        let user_data = tempfile::tempdir().unwrap();
        let app = mock_app();
        let config: AppConfig = Arc::new(AppConfigStore::open(user_data.path()));
        app.manage(config);
        app.manage(Http::new(|_: &str| Err(pipette_net::HttpError::Network("offline".into()))));

        let lock = UserDataLock::take(user_data.path()).unwrap();
        drop(manage(app.handle(), user_data.path(), lock).unwrap());

        assert!(!app.state::<pipette_typing_analytics::SyncRuntime>().is_quitting());
        macro_rules! managed {
            ($($state:ty),+ $(,)?) => {$(
                assert!(app.try_state::<$state>().is_some(), "{} is not managed", stringify!($state));
            )+};
        }
        managed!(
            Arc<Services>,
            pipette_services::sync::account::SyncAccount,
            pipette_sync_pending::PendingStore,
            crate::sync_commands::SyncSecrets,
            pipette_typing_datasets::LanguageStore,
            pipette_keyboard_stores::StoreContext,
            pipette_keyboard_stores::TypingTextStore,
            pipette_typing_analytics::SyncRuntime,
            Arc<pipette_typing_analytics::Recorder>,
            Arc<pipette_typing_analytics::DataOps>,
            Arc<pipette_typing_analytics::TypingAnalytics>,
            Arc<pipette_sync::preflight::Preflight>,
            Arc<pipette_sync::triggers::SyncTriggers>,
            Arc<pipette_sync::dispatch::UnitSync>,
            Arc<pipette_sync::execute::SyncExecutor>,
            Arc<pipette_sync::analytics::AnalyticsSync>,
            Arc<pipette_sync::typing_remote::RemoteTyping>,
            Arc<pipette_sync::password::change::PasswordChange>,
            Arc<pipette_sync::reset::Resets>,
            Arc<crate::hub_commands::setup::Hub>,
        );
    }
}
