// SPDX-License-Identifier: GPL-2.0-or-later
//! The key built into the program can check a signature: a minisign public
//! key in base64.

#![allow(clippy::unwrap_used)]

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use minisign_verify::PublicKey;
use pipette_update::RELEASE_PUBKEY;

#[test]
fn the_built_in_key_is_a_minisign_public_key() {
    let file = String::from_utf8(STANDARD.decode(RELEASE_PUBKEY).unwrap()).unwrap();
    PublicKey::decode(&file).unwrap();
}
