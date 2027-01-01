// SPDX-License-Identifier: GPL-2.0-or-later
//! Where the MCP sidecar (`pipette-mcp`, which every package puts beside the
//! app) is, for the client configuration Settings shows. It sits next to the
//! app's executable. An AppImage mounts that directory at a new path each run,
//! so there the sidecar is first copied to `~/.local/bin/pipette-mcp`
//! ([`install_from_app_image`]) and the configuration names the copy.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use serde::Serialize;

const SIDECAR: &str = if cfg!(windows) { "pipette-mcp.exe" } else { "pipette-mcp" };

/// The sidecar next to the running executable.
fn bundled() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.join(SIDECAR))
}

/// Whether the app runs from an AppImage. `APPIMAGE` alone does not tell:
/// a program started from an AppImage inherits it, and a build of one's own
/// would then install its sidecar over the released app's copy.
pub fn in_app_image() -> bool {
    pipette_fs::is_appimage_run()
}

/// `~/.local/bin`, where the AppImage's sidecar is installed.
fn install_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(|home| PathBuf::from(home).join(".local/bin"))
}

/// The sidecar a client should start, if there is one: the installed copy
/// in an AppImage, otherwise the one next to the executable.
pub fn path() -> Option<String> {
    let path = if in_app_image() { install_dir()?.join(SIDECAR) } else { bundled()? };
    path.is_file().then(|| path.to_string_lossy().into_owned())
}

/// Whether the AppImage's sidecar differs from the copy installed in
/// `~/.local/bin` (an older app's), so a client would start the old one.
/// `false` outside an AppImage and before the first install.
pub fn installed_is_outdated() -> bool {
    if !in_app_image() {
        return false;
    }
    match (bundled(), install_dir()) {
        (Some(bundled), Some(dir)) => differs(&bundled, &dir.join(SIDECAR)),
        _ => false,
    }
}

/// A file's size and modification time: what the comparison's cache is
/// keyed by.
type Stamp = (u64, Option<SystemTime>);

/// The last comparison, keyed by both files' stamps. Settings polls the
/// status every few seconds; this keeps it from reading both files each
/// time.
static LAST_COMPARISON: Mutex<Option<((Stamp, Stamp), bool)>> = Mutex::new(None);

fn stamp(meta: &std::fs::Metadata) -> Stamp {
    (meta.len(), meta.modified().ok())
}

/// Whether both files exist and their contents differ: sizes first, then
/// the bytes (cached while neither file's stamp changes).
fn differs(bundled: &Path, installed: &Path) -> bool {
    let (Ok(a), Ok(b)) = (std::fs::metadata(bundled), std::fs::metadata(installed)) else {
        return false;
    };
    if a.len() != b.len() {
        return true;
    }
    let key = (stamp(&a), stamp(&b));
    let mut cache = LAST_COMPARISON.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((cached_key, result)) = *cache
        && cached_key == key
    {
        return result;
    }
    let result = match (std::fs::read(bundled), std::fs::read(installed)) {
        (Ok(a), Ok(b)) => a != b,
        _ => false,
    };
    *cache = Some((key, result));
    result
}

fn forget_comparison() {
    *LAST_COMPARISON.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
}

/// Copies `source` to `dir/pipette-mcp` (executable), replacing an older
/// copy through a temp file so a client starting it never sees half of it.
pub fn install(source: &Path, dir: &Path) -> io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let target = dir.join(SIDECAR);
    let temp = dir.join(format!(".{SIDECAR}.tmp"));
    std::fs::copy(source, &temp)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o755))?;
    }
    let renamed = std::fs::rename(&temp, &target).inspect_err(|_| {
        let _ = std::fs::remove_file(&temp);
    });
    forget_comparison();
    renamed?;
    Ok(target)
}

/// The answer of an install: the installed path, or why not.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpInstallResult {
    pub success: bool,
    pub path: Option<String>,
    pub error: Option<String>,
}

/// Installs the AppImage's sidecar into `~/.local/bin`.
pub fn install_from_app_image() -> McpInstallResult {
    let fail = |error: String| McpInstallResult { success: false, path: None, error: Some(error) };
    if !in_app_image() {
        return fail("the sidecar is installed only from the AppImage".into());
    }
    let (Some(source), Some(dir)) = (bundled(), install_dir()) else {
        return fail("the sidecar or the home directory was not found".into());
    };
    match install(&source, &dir) {
        Ok(path) => {
            log::info!("[mcp] installed the sidecar at {}", path.display());
            McpInstallResult { success: true, path: Some(path.to_string_lossy().into_owned()), error: None }
        }
        Err(err) => {
            log::error!("[mcp] failed to install the sidecar: {err}");
            fail(err.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_copies_the_sidecar_and_replaces_an_older_copy() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source");
        std::fs::write(&source, b"new").unwrap();
        let bin = dir.path().join("home/.local/bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join(SIDECAR), b"old").unwrap();
        let installed = install(&source, &bin).unwrap();
        assert_eq!(installed, bin.join(SIDECAR));
        assert_eq!(std::fs::read(&installed).unwrap(), b"new");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&installed).unwrap().permissions().mode() & 0o777, 0o755);
        }
        assert_eq!(std::fs::read_dir(&bin).unwrap().count(), 1);
    }

    #[test]
    fn an_installed_copy_is_outdated_only_when_its_contents_differ() {
        let dir = tempfile::tempdir().unwrap();
        let (bundled, installed) = (dir.path().join("bundled"), dir.path().join("installed"));
        std::fs::write(&bundled, b"new").unwrap();
        assert!(!differs(&bundled, &installed));
        std::fs::write(&installed, b"new").unwrap();
        assert!(!differs(&bundled, &installed));
        // Same size: a write within the clock's granularity can keep the
        // stamp, so the cache is dropped as an install drops it.
        std::fs::write(&installed, b"old").unwrap();
        forget_comparison();
        assert!(differs(&bundled, &installed));
        std::fs::write(&installed, b"older").unwrap();
        assert!(differs(&bundled, &installed));
    }

    #[test]
    fn install_fails_without_the_source() {
        let dir = tempfile::tempdir().unwrap();
        assert!(install(&dir.path().join("missing"), dir.path()).is_err());
    }
}
