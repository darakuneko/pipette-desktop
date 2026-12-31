// SPDX-License-Identifier: GPL-2.0-or-later
//! The in-app update, without a window. It does what the Tauri app's updater
//! does, from the same manifests and release files:
//!
//! 1. [`Setup::resolve`] says whether this process updates itself, and from
//!    which manifest.
//! 2. [`Updater::check`] reads the manifest; [`Updater::download`] fetches the
//!    file it names and checks its minisign signature, which must carry the
//!    announced version: the manifest itself is not signed, so without that
//!    an older signed release could be offered as a newer one.
//! 3. [`install::install_and_record`] puts the new program in place. The
//!    caller runs its quit sequence before, and after it starts the new
//!    program or ends, as the answer says. Nothing runs alongside the
//!    replacement, so a quit cannot cut it short.
//!
//! When the install fails the program ends all the same, and the next start
//! reads the failure ([`take_failure`]): it never goes back to work with its
//! files half replaced.

// The variables of the development tools let a process install what another
// key signed. Every release is built without debug assertions.
#[cfg(all(feature = "dev-tools", not(debug_assertions)))]
compile_error!(
    "the dev-tools feature of pipette-update is not allowed without debug assertions: it lets the \
     environment replace the key updates are verified with"
);

mod error;
mod failure;
pub mod install;
mod manifest;
mod policy;
mod signature;
mod updater;

pub use error::{UpdateError, UpdateErrorCode};
pub use failure::{FAILURE_FILE, UpdateFailure, take_failure, write_failure};
pub use policy::{
    Channel, MANIFEST_TAG, MANIFEST_URL_ENV, RELEASE_DOWNLOAD_PREFIX, RELEASE_PUBKEY, REPOSITORY_URL,
    Running, Setup, channel_for, manifest_url, release_page_url, should_offer,
};
pub use signature::SignatureError;
pub use updater::{Update, Updater, Verified};
