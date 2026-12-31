// SPDX-License-Identifier: GPL-2.0-or-later
//! The start of the program, in the order of the Tauri app: refuse while the
//! 0.4 build holds the userData directory, take it for this process, and only
//! then write to it (the log, the app config); then the services, the session
//! and the window.
//!
//! A second launch hands over to the running app before it touches the
//! directory, and ends.

use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui_kit::QuitMode;
use pipette_app_config::AppConfigStore;
use pipette_hid::{HidService, VirtualDeviceMode};
use pipette_services::owner::UserDataLock;
use pipette_typing_analytics::identity::{os_arch, os_platform, os_release};

use super::backend::APP_VERSION;
use super::{Backend, BackendDeps, os::OsHooks, refusal, startup_failure};
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
use super::{Inbound, single_instance};
use crate::assets::Assets;

/// The directory the log files are written to.
fn log_dir(user_data: &Path) -> PathBuf {
    user_data.join("logs")
}

fn start_log(user_data: &Path) {
    if let Err(err) = pipette_logger::init(log_dir(user_data), std::env::home_dir().as_deref()) {
        log::error!("the log file is unavailable: {err}");
    }
}

fn apply_stored_debug_mode(config: &AppConfigStore) {
    let stored = match config.get("debugMode") {
        Ok(stored) => stored,
        Err(err) => {
            log::error!("[app-config] failed to read debugMode: {err}");
            return;
        }
    };
    apply_debug_mode(stored.is_some_and(|value| value.is_truthy()));
}

/// Applies Debug Mode to the log files: on, lines go to them from now on, and
/// the version and the system are logged first; off, the files are removed and
/// nothing more is written to them.
pub(super) fn apply_debug_mode(enabled: bool) {
    if let Err(err) = pipette_logger::set_file_enabled(enabled) {
        log::warn!("The log files could not be switched: {err}");
    }
    if enabled {
        log::info!("Pipette {APP_VERSION} on {} {} ({})", os_platform(), os_release(), os_arch());
    }
}

/// Removes what the 0.4 build left in `user_data` on a thread of its own, so
/// the start does not wait on it.
fn spawn_v04_cleanup(user_data: PathBuf) {
    let spawned = std::thread::Builder::new().name("v04-leftovers".into()).spawn(move || {
        let removed = pipette_fs::remove_v04_leftovers(&user_data);
        if removed > 0 {
            log::info!("removed {removed} entries the 0.4 build left in the userData directory");
        }
    });
    if let Err(err) = spawned {
        log::warn!("cannot start the removal of the 0.4 leftovers: {err}");
    }
}

/// On Windows, holds the 0.4 build's `lockfile` until the process ends, so
/// that a 0.4 build cannot take the directory.
#[cfg(target_os = "windows")]
fn lock_against_v04(dir: &Path) -> Result<(), String> {
    use std::sync::OnceLock;
    use std::time::{Duration, Instant};
    static HELD: OnceLock<std::fs::File> = OnceLock::new();
    let lock = dir.join(pipette_fs::V04_LOCKFILE);
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match pipette_fs::hold_lockfile(dir) {
            Ok(file) => {
                let _ = HELD.set(file);
                return Ok(());
            }
            Err(pipette_fs::LockfileError::InUse) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(pipette_fs::LockfileError::InUse) => return Err(refusal::v04_running(dir, None, &lock)),
            Err(err) => return Err(refusal::lock_failed(&lock, &err)),
        }
    }
}

/// Passes the second launches on to the main thread.
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
fn forward_launches(mut launches: tokio::sync::mpsc::UnboundedReceiver<()>, backend: &Backend) {
    let Some(runtime) = backend.runtime() else { return };
    let inbound = backend.inbound();
    runtime.spawn(async move {
        while launches.recv().await.is_some() {
            let _ = inbound.send(Inbound::SecondLaunch);
        }
    });
}

/// Runs the app on `user_data` until it quits.
pub fn run(user_data: PathBuf) -> ExitCode {
    // Refused before the directory is taken: without a display no window
    // could ever open, and the app would hold the directory unseen.
    #[cfg(all(unix, not(target_os = "macos")))]
    if !has_display() {
        eprintln!("Pipette can't start: there is no display (DISPLAY and WAYLAND_DISPLAY are unset)");
        return ExitCode::FAILURE;
    }
    // Before the log exists: nothing is written to the directory of a
    // running 0.4 build.
    if let Some(holder) = pipette_fs::v04_lock_holder(&user_data) {
        let lock = user_data.join(pipette_fs::V04_LOCK_FILE);
        return refusal::refuse(&refusal::v04_running(&user_data, Some(holder.pid), &lock));
    }
    // Before the lock, so that a second launch hands over instead of being
    // refused by it.
    #[cfg(target_os = "linux")]
    let claimed = single_instance::claim(&single_instance::Bus::Session);
    #[cfg(target_os = "windows")]
    let claimed = single_instance::claim(&user_data);
    #[cfg(target_os = "macos")]
    let claimed = single_instance::claim();
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
    let instance = match claimed {
        single_instance::Claim::First(instance, launches) => Ok((instance, launches)),
        single_instance::Claim::Second => return ExitCode::SUCCESS,
        single_instance::Claim::Unanswered(reason) => {
            eprintln!("The running instance did not take the hand-over: {reason}");
            return refusal::refuse(&refusal::not_responding());
        }
        single_instance::Claim::Unavailable(reason) => Err(reason),
    };
    #[cfg(target_os = "windows")]
    if let Err(message) = lock_against_v04(&user_data) {
        return refusal::refuse(&message);
    }
    let lock = match UserDataLock::take(&user_data) {
        Ok(lock) => lock,
        Err(err) => return refusal::refuse(&refusal::data_folder_refused(&err)),
    };
    start_log(&user_data);
    // Opened before the first line, so the log files follow the stored Debug
    // Mode from the start.
    let config = Arc::new(AppConfigStore::open(&user_data));
    apply_stored_debug_mode(&config);
    log::info!("Pipette starting");
    spawn_v04_cleanup(user_data.clone());
    let hid = Arc::new(HidService::new(VirtualDeviceMode::from_env()));
    #[cfg(all(unix, feature = "dev-tools"))]
    super::dev_virtual::listen(hid.virtual_device());
    let started = Backend::start(BackendDeps { user_data, lock, config, hid });
    let (backend, inbound) = match started {
        Ok(started) => started,
        Err(err) => {
            log::error!("the app could not start: {err}");
            return refusal::refuse(&format!("Pipette can't start: {err}"));
        }
    };
    // Installed before the window opens: a signal from then on runs the quit
    // sequence.
    backend.listen_for_termination();
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
    let instance = match instance {
        Ok((instance, launches)) => {
            forward_launches(launches, &backend);
            Some(instance)
        }
        Err(reason) => {
            log::warn!("A second start will not be handed over to this one: {reason}");
            None
        }
    };
    let os = OsHooks::system(&backend);
    let services = Arc::clone(&backend.services);

    let failed = Arc::new(AtomicBool::new(false));
    let report = Arc::clone(&failed);
    // Where the platform or its graphics cannot start, GPUI panics instead of
    // returning an error on Windows.
    let ran = panic::catch_unwind(AssertUnwindSafe(move || {
        let application = gpui_kit::application().with_assets(Assets).with_quit_mode(QuitMode::Explicit);
        application.on_reopen(super::show_window);
        application.run(move |cx| {
            crate::app::init(cx);
            cx.set_global(super::FailureNotice(Arc::new(startup_failure::show)));
            super::init(backend, inbound, os, cx);
            #[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
            super::hold_until_relaunch(instance, cx);
            super::open_first_window(cx);
            super::settings_sync::start_at_launch(cx);
            services.start_hub_background();
            cx.on_app_quit(move |cx| {
                report.store(super::has_failed(cx), Ordering::SeqCst);
                async {}
            })
            .detach();
        });
    }));
    if let Err(payload) = ran {
        let Some(message) = startup_failure::panic_message(payload.as_ref()) else {
            panic::resume_unwind(payload);
        };
        startup_failure::show(&message);
        return ExitCode::FAILURE;
    }
    if failed.load(Ordering::SeqCst) { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn has_display() -> bool {
    ["DISPLAY", "WAYLAND_DISPLAY"]
        .into_iter()
        .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
}
