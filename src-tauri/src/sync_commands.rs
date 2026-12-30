// SPDX-License-Identifier: GPL-2.0-or-later
//! The Cloud Sync commands, one module per group, on the sync the services
//! build (`pipette_services::sync`). The secrets (the Google tokens and the
//! sync password) stay in the backend: [`SyncSecrets`] holds the secret
//! store and the sign-in, and the commands answer the page only with
//! statuses and results.

pub mod analytics_remote;
pub mod auth;
pub mod data;
pub mod execute;
pub mod password;
pub mod password_change;
pub mod preflight;
pub mod reset;
pub mod result;
pub mod trash;
#[cfg(any(test, feature = "dev-tools"))]
pub mod triggers;

pub use pipette_services::sync::SyncSecrets;

/// Manages the sync's secrets on a test app: an in-memory key store, no
/// usable Google endpoint (a sign-in is refused at once, as in a build whose
/// endpoint variables are unusable) and a browser that never opens.
#[cfg(test)]
pub fn manage_for_tests<R: tauri::Runtime>(app: &tauri::AppHandle<R>, user_data: &std::path::Path) {
    use std::sync::Arc;

    use pipette_net::{HttpError, HttpRequest};
    use tauri::Manager;

    let offline = |_: HttpRequest| Err(HttpError::Network("offline".to_owned()));
    let mut config = pipette_services::sync::auth_config(String::new(), String::new(), Arc::new(offline));
    config.hub_test_account = Arc::new(|| None);
    let keystore = Arc::new(pipette_secret_store::MemoryKeystore::default());
    app.manage(SyncSecrets::new(user_data, keystore, config));
    app.manage(crate::shell::AuthBrowser::new(|_| Err("no browser in the tests".to_owned())));
}
