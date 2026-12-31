// SPDX-License-Identifier: GPL-2.0-or-later
//! The Hub commands, one module per domain, on crates/pipette-hub. The Hub
//! JWT and the Google id_token stay in the backend; the commands answer the
//! page with results only. The services settle where the Hub requests go and
//! build the Hub before the window opens (`pipette_services::hub`).

pub mod account;
pub mod analytics;
pub mod favorite;
pub mod key_labels;
pub mod packs;
pub mod posts;
pub mod setup;
