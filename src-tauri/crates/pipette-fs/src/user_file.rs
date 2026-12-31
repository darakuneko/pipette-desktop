// SPDX-License-Identifier: GPL-2.0-or-later
//! Writing a file the user chose, so that a failed write leaves what was
//! there: through a temporary file and a rename, keeping the file's
//! permissions and writing through a link to it. Where no new file may be made
//! beside it, the file is written in place, and put back when that fails.

use std::collections::hash_map::RandomState;
use std::fs::{self, File, OpenOptions};
use std::hash::{BuildHasher as _, Hasher as _};
use std::io::{self, ErrorKind, Read as _, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::atomic::temp_file_name;

/// Links followed before giving up, as the kernel does.
const MAX_LINKS: usize = 40;

/// The file `path` names, at the end of its links; it need not exist. On
/// Windows a junction counts as a link.
fn target_of(path: &Path) -> io::Result<PathBuf> {
    let mut target = path.to_path_buf();
    for _ in 0..MAX_LINKS {
        // Asked first: what reading the link of a plain file fails with
        // differs between the systems.
        match fs::symlink_metadata(&target) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                let link = fs::read_link(&target)?;
                target = target.parent().map_or_else(|| link.clone(), |dir| dir.join(&link));
            }
            Ok(_) => return Ok(target),
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(target),
            Err(err) => return Err(err),
        }
    }
    Err(io::Error::other("too many links"))
}

/// Writes `content` to the file `path` the user chose.
pub fn write_user_file(path: &Path, content: &[u8]) -> io::Result<()> {
    let target = target_of(path)?;
    let existing = match fs::metadata(&target) {
        Ok(metadata) => Some(metadata),
        Err(err) if err.kind() == ErrorKind::NotFound => None,
        Err(err) => return Err(err),
    };
    // A device or a pipe takes the bytes as they come.
    if existing.as_ref().is_some_and(|m| !m.is_file()) {
        return fs::write(&target, content);
    }
    // A file that may not be written is left alone, as a rename would not.
    if existing.is_some() {
        OpenOptions::new().write(true).open(&target)?;
    }
    let random = RandomState::new().build_hasher().finish();
    let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let temp = target.with_file_name(temp_file_name(&name, std::process::id(), random));
    let mut file = match OpenOptions::new().write(true).create_new(true).open(&temp) {
        Ok(file) => file,
        Err(err) if err.kind() == ErrorKind::PermissionDenied && existing.is_some() => {
            return overwrite(&target, content);
        }
        Err(err) => return Err(err),
    };
    let written = (|| {
        file.write_all(content)?;
        if let Some(existing) = &existing {
            file.set_permissions(existing.permissions())?;
        }
        file.sync_all()?;
        fs::rename(&temp, &target)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
    written
}

/// What [`replace`] writes to.
trait Content: Write + io::Seek {
    fn resize(&mut self, length: u64) -> io::Result<()>;
    /// Has the content written to the disk, where a write put off can still
    /// fail.
    fn sync(&mut self) -> io::Result<()>;
}

impl Content for File {
    fn resize(&mut self, length: u64) -> io::Result<()> {
        self.set_len(length)
    }

    fn sync(&mut self) -> io::Result<()> {
        self.sync_all()
    }
}

fn overwrite(path: &Path, content: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().read(true).write(true).open(path)?;
    let mut old = Vec::new();
    file.read_to_end(&mut old)?;
    replace(&mut file, &old, content)
}

/// Turns `old`, the content of `file`, into `new`; on a failure it is `old`
/// again. The part past the old length goes first, so that a full disk is
/// met before anything of the old content is written over.
fn replace(file: &mut impl Content, old: &[u8], new: &[u8]) -> io::Result<()> {
    let written = (|| {
        if let Some(tail) = new.get(old.len()..) {
            file.seek(SeekFrom::Start(old.len() as u64))?;
            file.write_all(tail)?;
            file.flush()?;
        }
        file.seek(SeekFrom::Start(0))?;
        file.write_all(&new[..new.len().min(old.len())])?;
        file.flush()?;
        file.resize(new.len() as u64)?;
        file.sync()
    })();
    if written.is_err() {
        let restored = file
            .seek(SeekFrom::Start(0))
            .and_then(|_| file.write_all(old))
            .and_then(|()| file.resize(old.len() as u64))
            .and_then(|()| file.sync());
        if let Err(err) = restored {
            log::error!("The file could not be put back as it was: {err}");
        }
    }
    written
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    #[cfg(unix)]
    use tempfile::TempDir;

    use super::*;

    /// A disk with room for `room` more bytes of the file.
    struct Full {
        file: Cursor<Vec<u8>>,
        room: usize,
        fails_sync: bool,
    }

    impl Write for Full {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let end = self.file.position() as usize + bytes.len();
            let grows = end.saturating_sub(self.file.get_ref().len());
            if grows > self.room {
                return Err(io::Error::from(ErrorKind::StorageFull));
            }
            self.room -= grows;
            self.file.write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl io::Seek for Full {
        fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
            self.file.seek(to)
        }
    }

    impl Content for Full {
        fn resize(&mut self, length: u64) -> io::Result<()> {
            self.file.get_mut().resize(length as usize, 0);
            Ok(())
        }

        fn sync(&mut self) -> io::Result<()> {
            if self.fails_sync { Err(io::Error::from(ErrorKind::StorageFull)) } else { Ok(()) }
        }
    }

    #[test]
    fn a_write_in_place_keeps_the_old_content_when_the_disk_is_full() {
        let mut full = Full { file: Cursor::new(b"old".to_vec()), room: 2, fails_sync: false };
        assert!(replace(&mut full, b"old", b"much longer").is_err());
        assert_eq!(full.file.get_ref(), b"old");
        let mut room = Full { file: Cursor::new(b"old text".to_vec()), room: 0, fails_sync: false };
        replace(&mut room, b"old text", b"new").unwrap();
        assert_eq!(room.file.get_ref(), b"new");
        let mut late = Full { file: Cursor::new(b"old".to_vec()), room: 20, fails_sync: true };
        assert!(replace(&mut late, b"old", b"much longer").is_err());
        assert_eq!(late.file.get_ref(), b"old");
    }

    #[test]
    fn a_file_that_is_there_is_replaced_and_one_that_is_not_is_made() {
        let dir = tempfile::TempDir::new().unwrap();
        let file = dir.path().join("kept.vil");
        write_user_file(&file, b"old").unwrap();
        write_user_file(&file, b"new").unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"new");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_and_the_permissions_stay() {
        use std::os::unix::fs::{PermissionsExt as _, symlink};
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("kept.vil");
        std::fs::write(&file, "old").unwrap();
        std::fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
        let link = dir.path().join("link.vil");
        symlink("kept.vil", &link).unwrap();

        write_user_file(&link, b"new").unwrap();

        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read(&file).unwrap(), b"new");
        assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o640);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_takes_no_new_file_still_takes_the_content() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("kept.vil");
        std::fs::write(&file, "a longer old content").unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o555)).unwrap();
        let written = write_user_file(&file, b"new");
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755)).unwrap();
        written.unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"new");
    }

    #[cfg(unix)]
    #[test]
    fn a_file_that_may_not_be_written_is_refused() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("kept.vil");
        std::fs::write(&file, "old").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o444)).unwrap();
        assert!(write_user_file(&file, b"new").is_err());
        assert_eq!(fs::read(&file).unwrap(), b"old");
    }
}
