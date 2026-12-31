// SPDX-License-Identifier: GPL-2.0-or-later
//! Replacing the AppImage. The new image is written next to the old one and
//! renamed over it in one step: the path always holds a whole program, and a
//! failure leaves the old one as it was. The running program keeps the old
//! file, which it has open, until it ends.

use std::io::{self, Write as _};
use std::path::Path;

/// Puts `bytes` in place of the file `appimage`, with its permissions.
pub(super) fn replace(appimage: &Path, bytes: &[u8]) -> io::Result<()> {
    let permissions = std::fs::metadata(appimage)?.permissions();
    let parent = appimage.parent().ok_or_else(|| io::Error::other("the AppImage has no directory"))?;
    // In the same directory, so that the rename stays within one file system.
    // Removed again unless it takes the old file's place.
    let mut staged = tempfile::Builder::new().prefix(".pipette-update-").tempfile_in(parent)?;
    staged.write_all(bytes)?;
    staged.as_file().set_permissions(permissions)?;
    staged.as_file().sync_all()?;
    staged.persist(appimage).map_err(|err| err.error)?;
    Ok(())
}

#[cfg(target_os = "linux")]
pub(super) fn install_over_running(
    update: &crate::updater::Verified,
) -> Result<super::AfterInstall, crate::error::UpdateError> {
    use crate::error::UpdateError;

    // `APPIMAGE` alone is not trusted: a program started from an AppImage
    // inherits another's.
    let image = std::env::var_os("APPIMAGE").filter(|_| pipette_fs::is_appimage_run());
    let image = std::path::PathBuf::from(image.ok_or(UpdateError::NotReplaceable("not run as an AppImage"))?);
    replace(&image, update.bytes())?;
    Ok(super::AfterInstall::Relaunch(super::Relaunch {
        program: image,
        args: std::env::args_os().skip(1).collect(),
    }))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // A test fails on a broken setup.

    use std::io::Read as _;
    use std::os::unix::fs::PermissionsExt as _;

    use super::*;

    fn mode(path: &Path) -> u32 {
        std::fs::metadata(path).unwrap().permissions().mode() & 0o7777
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    fn installed(dir: &Path) -> std::path::PathBuf {
        let image = dir.join("My Pipette.AppImage");
        std::fs::write(&image, b"old image").unwrap();
        std::fs::set_permissions(&image, std::fs::Permissions::from_mode(0o750)).unwrap();
        image
    }

    #[test]
    fn the_new_image_takes_the_name_and_the_permissions_of_the_old_one() {
        let dir = tempfile::tempdir().unwrap();
        let image = installed(dir.path());
        let mut running = std::fs::File::open(&image).unwrap();
        replace(&image, b"new image").unwrap();
        assert_eq!(std::fs::read(&image).unwrap(), b"new image");
        assert_eq!(mode(&image), 0o750);
        assert_eq!(names(dir.path()), ["My Pipette.AppImage"]);
        // What runs from the old file still reads it.
        let mut old = String::new();
        running.read_to_string(&mut old).unwrap();
        assert_eq!(old, "old image");
    }

    #[test]
    fn a_failure_leaves_the_old_image_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("apps");
        std::fs::create_dir(&folder).unwrap();
        let image = installed(&folder);
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o555)).unwrap();
        // Root writes anyway: then there is nothing to check.
        if std::fs::write(folder.join("probe"), b"").is_err() {
            let err = replace(&image, b"new image").unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
            assert_eq!(std::fs::read(&image).unwrap(), b"old image");
            assert_eq!(names(&folder), ["My Pipette.AppImage"]);
        }
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn a_missing_image_is_not_created() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("gone.AppImage");
        assert_eq!(replace(&image, b"new").unwrap_err().kind(), io::ErrorKind::NotFound);
        assert!(names(dir.path()).is_empty());
    }
}
