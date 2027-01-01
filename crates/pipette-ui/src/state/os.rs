// SPDX-License-Identifier: GPL-2.0-or-later
//! What the app asks of the system beyond its windows and files: the tray
//! icon, starting at sign-in, hiding the window and the setting for less motion.
//! [`OsHooks::system`] asks the system; tests give their own.

use std::path::PathBuf;
use std::rc::Rc;

use tokio::sync::mpsc::UnboundedSender;

use super::backend::{Backend, Inbound};
use super::motion::ReducedMotion;
use super::tray::status::TrayStatus;
use super::window_visibility::{self, Hider};

pub struct OsHooks {
    pub tray: Box<dyn TrayPort>,
    /// Registers the app to start at sign-in, or unregisters it.
    pub autostart: Box<dyn Fn(bool)>,
    /// How to hide a window and show it again; `None` when it cannot be.
    pub visibility: Hider,
    /// A window in full screen is taken out of it before it is hidden, and
    /// put back when shown: macOS leaves an empty space behind otherwise.
    pub leaves_full_screen_to_hide: bool,
    pub reduced_motion: ReducedMotion,
}

/// The tray icon. What becomes of it arrives as [`TrayEvent`]s on the inbound
/// channel.
pub trait TrayPort {
    /// Shows the icon with `status`; the answers carry `generation`.
    fn show(&mut self, generation: u64, status: &TrayStatus);
    fn update(&mut self, status: &TrayStatus);
    /// Takes the icon away.
    fn remove(&mut self);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayEvent {
    /// The icon of `generation` is shown.
    Shown { generation: u64 },
    /// It is not shown: nothing draws it, or what did has gone.
    Unavailable { generation: u64, reason: String },
    /// The menu's Show, or a click on the icon.
    Show,
    /// The menu's Quit.
    Quit,
}

impl OsHooks {
    /// The system's tray and sign-in entry for `backend`.
    pub fn system(backend: &Backend) -> Self {
        let user_data: PathBuf = backend.user_data().to_path_buf();
        Self {
            tray: system_tray(backend.inbound(), backend.runtime()),
            autostart: Box::new(move |enabled| super::autostart::apply(enabled, &user_data)),
            visibility: Rc::new(window_visibility::of),
            leaves_full_screen_to_hide: cfg!(target_os = "macos"),
            reduced_motion: super::motion::system(backend.runtime()),
        }
    }
}

#[cfg(target_os = "linux")]
fn system_tray(
    inbound: UnboundedSender<Inbound>,
    runtime: Option<tokio::runtime::Handle>,
) -> Box<dyn TrayPort> {
    match runtime {
        Some(runtime) => Box::new(super::tray::linux::LinuxTray::new(inbound, runtime)),
        None => Box::new(NoTray(inbound)),
    }
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
fn system_tray(inbound: UnboundedSender<Inbound>, _: Option<tokio::runtime::Handle>) -> Box<dyn TrayPort> {
    Box::new(super::tray::native::NativeTray::new(inbound))
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
fn system_tray(inbound: UnboundedSender<Inbound>, _: Option<tokio::runtime::Handle>) -> Box<dyn TrayPort> {
    Box::new(NoTray(inbound))
}

/// A system without a tray: the icon is never shown.
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
struct NoTray(UnboundedSender<Inbound>);

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
impl TrayPort for NoTray {
    fn show(&mut self, generation: u64, _: &TrayStatus) {
        let reason = "this system has no tray".to_owned();
        let _ = self.0.send(Inbound::Tray(TrayEvent::Unavailable { generation, reason }));
    }

    fn update(&mut self, _: &TrayStatus) {}

    fn remove(&mut self) {}
}
