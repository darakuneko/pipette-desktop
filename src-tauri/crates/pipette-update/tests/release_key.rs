// SPDX-License-Identifier: GPL-2.0-or-later
//! The key built into the program is the one the releases are signed with,
//! as the Tauri app's configuration names it, and that configuration still
//! asks for the signed version.

#![allow(clippy::unwrap_used)]

use pipette_update::RELEASE_PUBKEY;

#[test]
fn the_key_is_the_tauri_app_s() {
    let config: serde_json::Value = serde_json::from_str(include_str!("../../../tauri.conf.json")).unwrap();
    let updater = &config["plugins"]["updater"];
    assert_eq!(updater["pubkey"], RELEASE_PUBKEY);
    assert_eq!(updater["requireSignedVersion"], true);
}
