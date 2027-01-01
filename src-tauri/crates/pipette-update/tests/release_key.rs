// SPDX-License-Identifier: GPL-2.0-or-later
//! The key built into the program is the one the releases are signed with,
//! as the configuration of `tauri bundle` names it, and that configuration
//! still asks for the signed version.

#![allow(clippy::unwrap_used)]

use pipette_update::RELEASE_PUBKEY;

#[test]
fn the_key_is_the_bundle_configuration_s() {
    let config: serde_json::Value =
        serde_json::from_str(include_str!("../../pipette-ui/tauri.conf.json")).unwrap();
    let updater = &config["plugins"]["updater"];
    assert_eq!(updater["pubkey"], RELEASE_PUBKEY);
    assert_eq!(updater["requireSignedVersion"], true);
}
