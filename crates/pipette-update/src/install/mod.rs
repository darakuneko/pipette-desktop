// SPDX-License-Identifier: GPL-2.0-or-later
//! Putting a verified update in place of the running program. Each system
//! has its own way, behind [`install_and_record`]:
//!
//! - Linux: the AppImage file is replaced; the caller starts it again.
//! - Windows: the NSIS installer is started, and the caller ends; the
//!   installer starts the new program when it is done.
//! - macOS: the application bundle is replaced; the caller opens it again.

#[cfg(any(target_os = "linux", all(test, unix)))]
mod appimage;
#[cfg(any(target_os = "macos", all(test, unix)))]
mod macos;
#[cfg(any(target_os = "windows", test))]
mod nsis;

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::UpdateError;
use crate::failure::{UpdateFailure, write_failure};
use crate::policy::{Setup, release_page_url};
use crate::updater::Verified;

/// The program to start once this one has ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relaunch {
    pub program: PathBuf,
    pub args: Vec<OsString>,
}

impl Relaunch {
    /// Starts it, after the caller has given up what only one program may
    /// hold (the userData lock, the single instance).
    pub fn spawn(&self) -> io::Result<()> {
        self.command()?.spawn().map(drop)
    }

    /// The command that starts it.
    fn command(&self) -> io::Result<Command> {
        let mut command = Command::new(&self.program);
        command.args(&self.args);
        #[cfg(target_os = "linux")]
        leave_behind(&mut command, std::env::var_os("APPDIR").map(PathBuf::from))?;
        Ok(command)
    }
}

/// Has the program `command` starts take along nothing of the AppImage mounted
/// at `mount`: no descriptor but the standard three, and neither those nor the
/// working directory inside it. What it held of that mount (also the pipe by
/// which the AppImage runtime knows its program runs) would keep the old
/// image's runtime, mount and replaced file until it ends.
#[cfg(target_os = "linux")]
fn leave_behind(command: &mut Command, mount: Option<PathBuf>) -> io::Result<()> {
    pipette_native::close_others_on_exec()?;
    let Some(mount) = mount.and_then(|mount| std::fs::canonicalize(mount).ok()) else { return Ok(()) };
    let inside = |link: &str| std::fs::read_link(link).is_ok_and(|path| path.starts_with(&mount));
    if inside("/proc/self/fd/0") {
        command.stdin(std::process::Stdio::null());
    }
    if inside("/proc/self/fd/1") {
        command.stdout(std::process::Stdio::null());
    }
    if inside("/proc/self/fd/2") {
        command.stderr(std::process::Stdio::null());
    }
    if inside("/proc/self/cwd") {
        command.current_dir("/");
    }
    Ok(())
}

/// Whether the running program can be replaced, tried before the app quits
/// for it: the folder that would be written takes a new file and lets that be
/// renamed. The replacement checks again.
pub fn check_replaceable(setup: &Setup) -> Result<(), UpdateError> {
    // A fake install replaces nothing.
    match replaced_folder().filter(|_| setup.fake_install.is_none()) {
        Some(folder) => Ok(try_a_file(&folder)?),
        None => Ok(()),
    }
}

/// The folder a replacement writes in: the AppImage's on Linux, the installed
/// program's on Windows. None on macOS, where an administrator is asked when
/// the user cannot write it.
fn replaced_folder() -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    let replaced = std::env::var_os("APPIMAGE").filter(|_| pipette_fs::is_appimage_run()).map(PathBuf::from);
    #[cfg(windows)]
    let replaced = std::env::current_exe().ok();
    #[cfg(not(any(target_os = "linux", windows)))]
    let replaced: Option<PathBuf> = None;
    replaced.and_then(|file| file.parent().map(Path::to_path_buf))
}

/// Makes a file in `folder` and renames it over another, as a replacement
/// does; neither stays.
fn try_a_file(folder: &Path) -> io::Result<()> {
    let file = || tempfile::Builder::new().prefix(".pipette-update-").tempfile_in(folder);
    // Closed before the rename, which Windows refuses otherwise.
    let (new, old) = (file()?.into_temp_path(), file()?.into_temp_path());
    new.persist(&old).map_err(|err| err.error)?;
    old.close()
}

/// What the running program does once the install step is over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AfterInstall {
    Relaunch(Relaunch),
    Exit,
}

/// Installs `update` over the running program. To be called after the quit
/// sequence. A failure is written in `user_data` for the next start, and the
/// answer is to end: the program never goes back to work.
pub fn install_and_record(setup: &Setup, update: &Verified, user_data: &Path) -> AfterInstall {
    record(setup, update, user_data, install_over_running)
}

fn record(
    setup: &Setup,
    update: &Verified,
    user_data: &Path,
    install: impl FnOnce(&Verified) -> Result<AfterInstall, UpdateError>,
) -> AfterInstall {
    let version = update.version();
    log::info!("[update] installing {version}");
    log::logger().flush();
    let installed = match &setup.fake_install {
        Some(record) => fake_install(update, record),
        None => install(update),
    };
    installed.unwrap_or_else(|err| {
        log::error!("[update] installing {version} failed: {err}");
        let backup_path = match &err {
            UpdateError::PreviousAppNotRestored(path) => Some(path.display().to_string()),
            _ => None,
        };
        write_failure(
            user_data,
            &UpdateFailure {
                version: version.to_owned(),
                code: err.code(),
                release_url: release_page_url(version),
                backup_path,
            },
        );
        AfterInstall::Exit
    })
}

/// Records the update in a file instead of installing it (development
/// tools).
fn fake_install(update: &Verified, record: &Path) -> Result<AfterInstall, UpdateError> {
    let text = serde_json::json!({ "version": update.version(), "size": update.bytes().len() }).to_string();
    pipette_fs::write_file_atomic(record, text.as_bytes())?;
    log::info!("[update] recorded the fake install of {} in {}", update.version(), record.display());
    Ok(AfterInstall::Exit)
}

#[cfg(target_os = "linux")]
use appimage::install_over_running;
#[cfg(target_os = "macos")]
use macos::install_over_running;
#[cfg(target_os = "windows")]
use nsis::install_over_running;

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn install_over_running(_update: &Verified) -> Result<AfterInstall, UpdateError> {
    Err(UpdateError::NotReplaceable("no release for this system"))
}

#[cfg(test)]
mod tests;
