// SPDX-License-Identifier: GPL-2.0-or-later
//! The Settings and Data windows of the app in headless windows, on services
//! whose Drive, key store, token endpoint and notice server are in memory: no
//! account, network or key store of the machine is used.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod data;
mod drive;
#[allow(dead_code)]
#[path = "../app/os.rs"]
mod os;
mod rig;
mod settings;
mod startup;
mod typing;
mod updates;
#[allow(dead_code)]
#[path = "../app/wire.rs"]
mod wire;
