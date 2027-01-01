// SPDX-License-Identifier: GPL-2.0-or-later
//! The Settings window, the update window ([`update`]) and the banner of a
//! newer sync format ([`banner`]).
//!
//! [`SettingsDialog`] shows what it is given ([`SettingsProps`]) and sends
//! [`SettingsEvent`]s; it reads and writes nothing itself. The owner:
//!
//! - writes the values of [`SettingsEvent::Set`] to the app's config, keeps
//!   the MCP status current while the integration is on, installs the MCP
//!   command and answers with [`SettingsDialog::mcp_installed`];
//! - opens the pack windows and the addresses of
//!   [`SettingsEvent::OpenExternal`];
//! - answers [`SettingsEvent::CheckForUpdate`] with
//!   [`SettingsDialog::update_checked`];
//! - shows the update window on [`SettingsEvent::ShowUpdate`];
//! - hands each [`sync::SyncRequest`] to the sync and password services and
//!   answers with [`SettingsDialog::answer`], after giving the state they left
//!   in the next props. The services decide what is allowed; the password
//!   reaches the owner only inside a request, as a [`sync::Secret`];
//! - rates a typed password (`CheckStrength`) with
//!   `pipette_services::Services::rate_password`: a new password needs a score
//!   of 4 before the form sends it.

pub mod banner;
mod dialog;
pub mod legal;
mod link;
pub mod model;
pub mod sync;
pub mod update;

pub use dialog::{HubData, HubRequest, SettingsDialog, SettingsEvent, SettingsProps, SettingsTab};
