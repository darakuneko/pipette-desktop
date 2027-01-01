// SPDX-License-Identifier: GPL-2.0-or-later
//! Replacing the application bundle, as the Tauri app's updater does: the
//! archive is unpacked next to the app's file system, and the two bundles
//! change places. Where the app's directory is not the user's to write, an
//! administrator is asked.
//!
//! Only std, `rustix` and the archive crates: the steps are tested on Linux.

use std::ffi::OsStr;
use std::io;
use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
use std::path::{Component, Path, PathBuf};

use flate2::read::GzDecoder;
use rustix::fs::{CWD, RenameFlags};

use crate::error::UpdateError;

/// The bundle `exe` is the program of: `<name>.app/Contents/MacOS/<exe>`.
fn bundle_of(exe: &Path) -> Option<&Path> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let bundle = contents.parent()?;
    let named = macos.file_name() == Some(OsStr::new("MacOS"))
        && contents.file_name() == Some(OsStr::new("Contents"))
        && bundle.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("app"));
    named.then_some(bundle)
}

/// Unpacks the `.app.tar.gz` of a release into `into`, without its first
/// directory (the bundle's own name, which the installed app keeps).
fn unpack(archive: &[u8], into: &Path) -> io::Result<()> {
    let mut archive = tar::Archive::new(GzDecoder::new(archive));
    for entry in archive.entries()? {
        let mut entry = entry?;
        let path: PathBuf = entry.path()?.components().skip(1).collect();
        if path.components().any(|part| !matches!(part, Component::Normal(_))) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "a path in the archive leaves it"));
        }
        let destination = into.join(path);
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent)?;
        }
        entry.unpack(&destination)?;
    }
    Ok(())
}

/// Exchanges the two directories in one step, so that the app's path is
/// never empty. Not every file system can.
fn swap(staged: &Path, app: &Path) -> io::Result<()> {
    rustix::fs::renameat_with(CWD, staged, CWD, app, RenameFlags::EXCHANGE).map_err(io::Error::from)
}

/// Moves `app` to `backup` and `staged` to `app`; when the second move fails,
/// the first is undone.
fn move_in(app: &Path, staged: &Path, backup: &Path) -> io::Result<()> {
    std::fs::rename(app, backup)?;
    std::fs::rename(staged, app).inspect_err(|_| {
        // The error worth telling is the one of the move that failed.
        let _ = std::fs::rename(backup, app);
    })
}

/// After a failed install, where the previous app is if it did not get back
/// to `app`. `backup` is then the only copy, in a temporary directory the
/// system empties, so it is moved next to `app`, or into `home`, as
/// `<name> (previous version).app`; where neither works, `backup_dir` is kept.
fn keep_backup(
    app: &Path,
    backup_dir: tempfile::TempDir,
    backup: &Path,
    home: Option<&Path>,
) -> Option<PathBuf> {
    if std::fs::symlink_metadata(app).is_ok() || std::fs::symlink_metadata(backup).is_err() {
        return None;
    }
    let mut name = app.file_stem().unwrap_or_default().to_os_string();
    name.push(" (previous version)");
    if let Some(extension) = app.extension() {
        name.push(".");
        name.push(extension);
    }
    let kept = [app.parent(), home]
        .into_iter()
        .flatten()
        .map(|dir| dir.join(&name))
        // A rename replaces an empty directory: never onto what is there.
        .filter(|kept| std::fs::symlink_metadata(kept).is_err())
        .find(|kept| std::fs::rename(backup, kept).is_ok());
    Some(kept.unwrap_or_else(|| {
        let _ = backup_dir.keep();
        backup.to_path_buf()
    }))
}

/// `path` as one word of `sh`, whatever characters it holds.
fn sh_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// `text` as an AppleScript string.
fn applescript_string(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', r"\\").replace('"', "\\\""))
}

/// The exchange of [`swap`] for the shell command run as administrator, which
/// has no command for it: JavaScript for Automation calls `renamex_np`
/// (2 is `RENAME_SWAP`).
const SWAP_SCRIPT: &str = r#"function run(argv) {
  ObjC.import("stdio");
  return $.renamex_np(argv[0], argv[1], 2) === 0 ? "swapped" : "failed";
}"#;

/// The command an administrator runs: the exchange, or where that fails the
/// two moves, deleting the previous app only once the new one is in place.
/// The moves run only when the exchange is known not to have happened: after
/// one they would put the previous app back.
fn privileged_command(app: &Path, staged: &Path, backup: &Path) -> String {
    let script = sh_quote(SWAP_SCRIPT);
    let [app, staged, backup] = [app, staged, backup].map(|path| sh_quote(&path.to_string_lossy()));
    format!(
        "case \"$(/usr/bin/osascript -l JavaScript -e {script} {staged} {app} 2>/dev/null)\" in swapped) rm -rf {staged};; failed) mv -f {app} {backup} && {{ mv -f {staged} {app} || {{ mv -f {backup} {app}; exit 1; }}; }} && rm -rf {backup};; *) exit 1;; esac"
    )
}

/// Puts the bundle of `archive` in place of `app`. `temp` is the system's
/// temporary directory, `elevate` runs a shell command as administrator.
fn replace(
    app: &Path,
    archive: &[u8],
    temp: &Path,
    home: Option<&Path>,
    elevate: impl FnOnce(&str) -> io::Result<()>,
) -> Result<(), UpdateError> {
    // The bundles change places by renames, which stay within one file
    // system. A symbolic link at `app` is itself what is replaced.
    let device = std::fs::symlink_metadata(app)?.dev();
    let root = [Some(temp), app.parent()]
        .into_iter()
        .flatten()
        .find(|dir| dir.metadata().is_ok_and(|metadata| metadata.dev() == device))
        .ok_or_else(|| {
            io::Error::new(io::ErrorKind::PermissionDenied, "no temporary directory on the app's volume")
        })?;
    let backup_dir = tempfile::Builder::new().prefix("pipette-previous-").tempdir_in(root)?;
    let staged = tempfile::Builder::new().prefix("pipette-updated-").tempdir_in(root)?;
    unpack(archive, staged.path())?;
    // The directory becomes the bundle, which every user of the machine must
    // be able to open.
    std::fs::set_permissions(staged.path(), std::fs::Permissions::from_mode(0o755))?;

    let backup = backup_dir.path().join("previous.app");
    let moved = match swap(staged.path(), app) {
        Err(err) if err.kind() != io::ErrorKind::PermissionDenied => {
            log::debug!("[update] cannot exchange the bundles ({err}), moving them");
            move_in(app, staged.path(), &backup)
        }
        other => other,
    };
    let moved = match moved {
        Err(err) if err.kind() == io::ErrorKind::PermissionDenied => {
            elevate(&privileged_command(app, staged.path(), &backup))
        }
        other => other,
    };
    if let Err(err) = moved {
        return Err(match keep_backup(app, backup_dir, &backup, home) {
            Some(kept) => {
                log::error!("[update] failed to install the update: {err}");
                UpdateError::PreviousAppNotRestored(kept)
            }
            None => err.into(),
        });
    }
    // Tells the Finder that the bundle changed.
    if let Err(err) = std::fs::File::open(app).and_then(|dir| dir.set_modified(std::time::SystemTime::now()))
    {
        log::debug!("[update] cannot touch the bundle: {err}");
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn ask_administrator(command: &str) -> io::Result<()> {
    let script = format!("do shell script {} with administrator privileges", applescript_string(command));
    let status = std::process::Command::new("/usr/bin/osascript").arg("-e").arg(script).status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::new(io::ErrorKind::PermissionDenied, "the app could not be moved into place"))
    }
}

#[cfg(target_os = "macos")]
pub(super) fn install_over_running(
    update: &crate::updater::Verified,
) -> Result<super::AfterInstall, UpdateError> {
    let exe = std::env::current_exe()?;
    let app = bundle_of(&exe).ok_or(UpdateError::NotReplaceable("not run from an application bundle"))?;
    let home = std::env::home_dir();
    replace(app, update.bytes(), &std::env::temp_dir(), home.as_deref(), ask_administrator)?;
    Ok(super::AfterInstall::Relaunch(super::Relaunch {
        program: "/usr/bin/open".into(),
        args: vec!["-n".into(), app.as_os_str().to_owned()],
    }))
}

#[cfg(test)]
#[path = "macos_tests.rs"]
mod tests;
