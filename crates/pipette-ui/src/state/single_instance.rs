// SPDX-License-Identifier: GPL-2.0-or-later
//! One running instance: a second start asks the first to show its window and
//! ends. On Linux the instance is the owner of [`NAME`] on the session bus,
//! with the interface versions 0.5 and 0.6 serve there, so this app and they
//! hand over to each other. On Windows it serves a named pipe ([`claim`]). On
//! macOS, which hands a second launch of an app bundle to the running one
//! itself (the reopen event), it listens on the socket of versions 0.5 and
//! 0.6, so that a copy started by hand hands over too. The userData directory
//! has a lock of its own.

#[cfg(any(target_os = "windows", test))]
mod handover;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "windows")]
mod pipe;
#[cfg(any(target_os = "macos", all(test, unix)))]
mod socket;

#[cfg(target_os = "linux")]
pub use linux::{Bus, NAME, SingleInstance, claim};
#[cfg(target_os = "windows")]
pub use pipe::{SingleInstance, claim};
#[cfg(target_os = "macos")]
pub use socket::Listening as SingleInstance;

/// Listens on the socket of the app, or hands over to whoever does.
#[cfg(target_os = "macos")]
pub fn claim() -> Claim {
    let path = socket::path_for(crate::app::APP_ID);
    match socket::take(&path, rustix::process::getuid().as_raw()) {
        socket::Taken::First(held, launches) => Claim::First(held, launches),
        socket::Taken::Second => Claim::Second,
        socket::Taken::Unanswered(reason) => Claim::Unanswered(reason),
        socket::Taken::Unavailable(reason) => Claim::Unavailable(reason),
    }
}

/// What [`claim`] found.
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
pub enum Claim {
    /// This is the instance; launches after it arrive on the channel.
    First(SingleInstance, tokio::sync::mpsc::UnboundedReceiver<()>),
    /// Another instance runs and was asked to show its window.
    Second,
    /// Another instance holds the name and did not take the hand-over.
    Unanswered(String),
    /// There is nothing to claim on; the app runs without the hand-over.
    Unavailable(String),
}
