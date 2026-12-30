// SPDX-License-Identifier: GPL-2.0-or-later
//! The Typing Test word lists and datasets (crates/pipette-typing-datasets).

use std::path::Path;

use pipette_net::Http;
use pipette_typing_datasets::LanguageStore;
use tokio::runtime::Handle;

/// The language store of `user_data` on the client `http`.
pub fn build(user_data: &Path, http: Http) -> LanguageStore {
    // The Hub URL override is read only in builds with the development
    // tools.
    LanguageStore::new(user_data, http, || pipette_net::hub_api_base(cfg!(feature = "dev-tools")))
}

/// Starts the move of the legacy downloads, which the word list calls wait
/// for.
pub fn start_migration(store: &LanguageStore, runtime: &Handle) {
    let store = store.clone();
    runtime.spawn(async move { store.migrated().await });
}
