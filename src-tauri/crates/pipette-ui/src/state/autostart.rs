// SPDX-License-Identifier: GPL-2.0-or-later
//! Starting at sign-in, through `pipette-autostart`: the entry the Tauri app
//! writes, taken over under the same name.

use std::path::Path;

/// Registers the app to start at sign-in, or unregisters it. Only a
/// distributed build reaches the real entry, and only a build with the
/// development tools reads `PIPETTE_DEV_AUTOSTART_DIR`, which must be inside
/// `user_data`.
pub fn apply(enabled: bool, user_data: &Path) {
    let distributed = pipette_fs::is_distributed_build(cfg!(release_profile) && !cfg!(feature = "dev-tools"));
    let env = pipette_autostart::Environment::of_process(distributed, cfg!(feature = "dev-tools"), user_data);
    pipette_autostart::apply(enabled, &env);
}
