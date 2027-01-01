// SPDX-License-Identifier: GPL-2.0-or-later
//! What an AppImage inherits from the process that started it. An update
//! starts the new image from the old one, whose environment points into the
//! old mount (library and data paths, the GTK settings of its start script):
//! those values would reach every program Pipette starts, such as the
//! browser, and name files that are gone.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
use std::os::unix::process::CommandExt as _;
use std::path::Path;
use std::process::Command;

/// The start of the name the AppImage runtime gives the directory it mounts an
/// image on.
const MOUNT_PREFIX: &[u8] = b".mount_";

/// Set by an AppImage's GTK start script to a path in its mount, beside
/// `GTK_THEME`, which it overrides with a theme of its choosing.
const GTK_PREFIX: &str = "GTK_DATA_PREFIX";
const GTK_THEME: &str = "GTK_THEME";

/// Whether `path` lies in the mount of an AppImage other than `own`.
fn in_other_mount(path: &[u8], own: &Path) -> bool {
    let path = Path::new(OsStr::from_bytes(path));
    !path.starts_with(own)
        && path.components().any(|part| part.as_os_str().as_bytes().starts_with(MOUNT_PREFIX))
}

/// `vars` without what points into another AppImage's mount: such entries
/// leave the `:`-separated lists, and a variable left empty goes. `None` when
/// there is nothing to remove.
pub fn without_other_mounts(
    vars: impl IntoIterator<Item = (OsString, OsString)>,
    own: &Path,
) -> Option<BTreeMap<OsString, OsString>> {
    let mut kept = BTreeMap::new();
    let (mut changed, mut gtk_script) = (false, false);
    for (name, value) in vars {
        let parts: Vec<&[u8]> = value.as_bytes().split(|byte| *byte == b':').collect();
        let own_parts: Vec<&[u8]> = parts.iter().copied().filter(|part| !in_other_mount(part, own)).collect();
        if own_parts.len() == parts.len() {
            kept.insert(name, value);
            continue;
        }
        changed = true;
        gtk_script |= name == GTK_PREFIX;
        if own_parts.iter().any(|part| !part.is_empty()) {
            kept.insert(name, OsString::from_vec(own_parts.join(&b':')));
        }
    }
    if gtk_script {
        kept.remove(OsStr::new(GTK_THEME));
    }
    changed.then_some(kept)
}

/// In an AppImage run, starts this program again in its own place with the
/// other images' entries removed, when there are any. On a failure it goes on
/// as it is. To be called before any thread is started.
pub fn leave_other_appimages() {
    if !pipette_fs::is_appimage_run() {
        return;
    }
    let (Some(own), Ok(program)) = (std::env::var_os("APPDIR"), std::env::current_exe()) else { return };
    let Some(vars) = without_other_mounts(std::env::vars_os(), Path::new(&own)) else { return };
    let error = Command::new(program).args(std::env::args_os().skip(1)).env_clear().envs(vars).exec();
    // The log is not open yet.
    eprintln!("Pipette could not clean its environment: {error}");
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN: &str = "/tmp/.mount_PipetNEW";

    fn cleaned(vars: &[(&str, &str)]) -> Option<BTreeMap<String, String>> {
        let vars = vars.iter().map(|(name, value)| (OsString::from(name), OsString::from(value)));
        without_other_mounts(vars, Path::new(OWN)).map(|kept| {
            kept.into_iter()
                .map(|(name, value)| (name.into_string().unwrap(), value.into_string().unwrap()))
                .collect()
        })
    }

    fn map(vars: &[(&str, &str)]) -> BTreeMap<String, String> {
        vars.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect()
    }

    #[test]
    fn an_environment_without_other_mounts_is_left_alone() {
        let vars = [
            ("PATH", "/tmp/.mount_PipetNEW/usr/bin:/usr/bin"),
            ("APPDIR", OWN),
            ("APPIMAGE", "/home/u/Pipette.AppImage"),
            ("GTK_THEME", "Adwaita:dark"),
            ("NOTE", "not a .mount_ path"),
        ];
        assert_eq!(cleaned(&vars), None);
    }

    #[test]
    fn what_points_into_the_old_mount_goes() {
        let vars = [
            ("LD_LIBRARY_PATH", "/tmp/.mount_PipetNEW/usr/lib:/tmp/.mount_PipettOLD/usr/lib/:/opt/lib"),
            ("XDG_DATA_DIRS", "/tmp/.mount_PipettOLD/usr/share:/usr/share:"),
            ("PYTHONHOME", "/tmp/.mount_PipettOLD/usr/"),
            ("GSETTINGS_SCHEMA_DIR", "/tmp/.mount_PipettOLD//usr/share/glib-2.0/schemas:"),
            ("GTK_DATA_PREFIX", "/tmp/.mount_PipettOLD"),
            ("GTK_THEME", "Adwaita:light"),
            ("LANG", "ja_JP.UTF-8"),
        ];
        let want = [
            ("LD_LIBRARY_PATH", "/tmp/.mount_PipetNEW/usr/lib:/opt/lib"),
            ("XDG_DATA_DIRS", "/usr/share:"),
            ("LANG", "ja_JP.UTF-8"),
        ];
        assert_eq!(cleaned(&vars), Some(map(&want)));
    }

    #[test]
    fn what_is_cleaned_stays_as_it_is() {
        let vars = [("XDG_DATA_DIRS", "/tmp/.mount_PipettOLD/usr/share:/usr/share")];
        let once = cleaned(&vars).unwrap();
        let again: Vec<(&str, &str)> = once.iter().map(|(n, v)| (n.as_str(), v.as_str())).collect();
        assert_eq!(cleaned(&again), None);
    }
}
