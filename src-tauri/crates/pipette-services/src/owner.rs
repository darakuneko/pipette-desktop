// SPDX-License-Identifier: GPL-2.0-or-later
//! One owner per userData directory: an OS file lock on [`OWNER_LOCK_FILE`]
//! in it, so two user interfaces never work on the same files at once. A
//! shell takes it ([`UserDataLock::take`]) before it writes anything into
//! the directory (the log, the app config), and
//! [`Services::new`](crate::Services::new) requires it. The lock is held
//! until the process ends, however it ends, so a crash leaves nothing to
//! clean up; the file itself stays. It is not one of the 0.4 build's lock
//! files (pipette-fs), which keep that build out.

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The name of the lock file in the userData directory. Nothing removes it:
/// a new file at the same path would be locked apart from the held one.
pub const OWNER_LOCK_FILE: &str = "owner.lock";

/// How long a held lock is tried again. A process that restarts the app (the
/// update's relaunch) starts the new one before it has ended itself. Longer
/// is not waited: a quit may still take its whole deadline, and a launch
/// that says nothing for that long is worse than one that is refused. A
/// second launch where no single-instance check reaches the first (Linux
/// without a session bus) is refused here too, which is intended: two
/// processes must not write one directory.
pub const OWNER_WAIT: Duration = Duration::from_secs(5);

const RETRY_INTERVAL: Duration = Duration::from_millis(100);

/// Why this process is not the owner of a userData directory.
#[derive(Debug, thiserror::Error)]
pub enum OwnerError {
    #[error("the data folder is in use by another Pipette:\n{}", dir.display())]
    InUse { dir: PathBuf },
    #[error("the data folder cannot be locked with {}: {source}", path.display())]
    Lock { path: PathBuf, source: io::Error },
}

/// [`Services::new`](crate::Services::new) got the lock of another directory
/// than the one it was to work on.
#[derive(Debug, thiserror::Error)]
#[error("the lock is on {}, not on the data folder {}", locked.display(), user_data.display())]
pub struct OtherDirectory {
    pub locked: PathBuf,
    pub user_data: PathBuf,
}

/// This process's hold on a userData directory. Dropping the value releases
/// nothing: the directory stays this process's until it ends, as tasks can
/// still be writing into it.
#[derive(Debug)]
pub struct UserDataLock {
    user_data: PathBuf,
}

impl UserDataLock {
    /// Locks `user_data`, creating it when it is missing, and tries again for
    /// up to [`OWNER_WAIT`] while another holds it, blocking the calling
    /// thread meanwhile. A second call of one process for the same directory
    /// is refused like another process's. A file system that has no locks is
    /// used without one. Nothing else in the directory is touched.
    pub fn take(user_data: &Path) -> Result<Self, OwnerError> {
        Self::take_within(user_data, OWNER_WAIT)
    }

    /// The directory held.
    pub fn user_data(&self) -> &Path {
        &self.user_data
    }

    fn take_within(user_data: &Path, wait: Duration) -> Result<Self, OwnerError> {
        let path = user_data.join(OWNER_LOCK_FILE);
        let failed = |source| OwnerError::Lock { path: path.clone(), source };
        let held = || Self { user_data: user_data.to_path_buf() };
        std::fs::create_dir_all(user_data).map_err(failed)?;
        // Std opens files so that a program this process starts does not
        // inherit them, and with them the lock.
        let file: File = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(failed)?;
        let deadline = Instant::now() + wait;
        loop {
            match file.try_lock() {
                Ok(()) => {
                    // Never closed: the end of the process releases the lock.
                    std::mem::forget(file);
                    return Ok(held());
                }
                Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                    std::thread::sleep(RETRY_INTERVAL);
                }
                Err(TryLockError::WouldBlock) => {
                    return Err(OwnerError::InUse { dir: user_data.to_path_buf() });
                }
                Err(TryLockError::Error(err)) if has_no_locks(&err) => {
                    log::warn!(
                        "the data folder cannot be locked here; another Pipette is not kept out: {err}"
                    );
                    return Ok(held());
                }
                Err(TryLockError::Error(err)) => return Err(failed(err)),
            }
        }
    }
}

/// Whether `err` of a lock attempt says that the file system has no locks,
/// as some network and user-space ones do, rather than that this lock cannot
/// be had.
fn has_no_locks(err: &io::Error) -> bool {
    // `ENOSYS` and `EOPNOTSUPP` on Unix.
    if err.kind() == io::ErrorKind::Unsupported {
        return true;
    }
    #[cfg(unix)]
    {
        use rustix::io::Errno;
        // `ENOTSUP` has a number of its own on macOS.
        Errno::from_io_error(err)
            .is_some_and(|errno| [Errno::NOLCK, Errno::NOTSUP, Errno::OPNOTSUPP].contains(&errno))
    }
    #[cfg(windows)]
    {
        // ERROR_INVALID_FUNCTION and ERROR_NOT_SUPPORTED.
        matches!(err.raw_os_error(), Some(1 | 50))
    }
    #[cfg(not(any(unix, windows)))]
    false
}

#[cfg(test)]
mod tests {
    use std::process::{Child, Command, Stdio};

    use tempfile::TempDir;

    use super::*;

    const HOLDER_DIR_ENV: &str = "PIPETTE_TEST_OWNER_DIR";
    const HOLDER_READY: &str = "holder-ready";
    const DEADLINE: Duration = Duration::from_secs(20);

    /// Not a test of its own: the process [`Holder`] starts. Takes the lock,
    /// starts a program that outlives it (Unix) and waits to be killed.
    #[test]
    #[ignore = "run by the other tests in a process of its own"]
    fn holder_helper() {
        let Some(dir) = std::env::var_os(HOLDER_DIR_ENV).map(PathBuf::from) else { return };
        UserDataLock::take_within(&dir, Duration::ZERO).unwrap();
        #[cfg(unix)]
        let started = Command::new("sleep").arg("60").stdout(Stdio::null()).spawn().unwrap().id();
        #[cfg(not(unix))]
        let started = 0;
        pipette_fs::write_file_atomic(&dir.join(HOLDER_READY), started.to_string().as_bytes()).unwrap();
        std::thread::sleep(Duration::from_secs(60));
    }

    /// Another process holding the lock of a directory.
    struct Holder {
        process: Child,
        /// The program it started, still running after it (Unix).
        #[cfg(unix)]
        started: String,
    }

    impl Holder {
        fn start(dir: &Path) -> Self {
            let process = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "owner::tests::holder_helper", "--ignored", "--test-threads=1"])
                .env(HOLDER_DIR_ENV, dir)
                .stdout(Stdio::null())
                .spawn()
                .unwrap();
            let ready = dir.join(HOLDER_READY);
            let start = Instant::now();
            while !ready.exists() {
                assert!(start.elapsed() < DEADLINE, "the holder did not take the lock");
                std::thread::sleep(Duration::from_millis(10));
            }
            Self {
                process,
                #[cfg(unix)]
                started: std::fs::read_to_string(ready).unwrap(),
            }
        }

        /// Ends the process as a crash does.
        fn kill(&mut self) {
            self.process.kill().unwrap();
            self.process.wait().unwrap();
        }
    }

    impl Drop for Holder {
        fn drop(&mut self) {
            let _ = self.process.kill();
            let _ = self.process.wait();
            #[cfg(unix)]
            let _ = Command::new("kill").arg(&self.started).status();
        }
    }

    fn take(dir: &Path, wait: Duration) -> Result<UserDataLock, OwnerError> {
        UserDataLock::take_within(dir, wait)
    }

    #[test]
    fn one_holder_at_a_time() {
        let dir = TempDir::new().unwrap();
        let lock = take(dir.path(), Duration::ZERO).unwrap();
        assert_eq!(lock.user_data(), dir.path());
        drop(lock);
        let refused = take(dir.path(), Duration::from_millis(200)).unwrap_err();
        assert!(matches!(&refused, OwnerError::InUse { dir: held } if held == dir.path()), "{refused:?}");
        assert!(refused.to_string().contains(&dir.path().display().to_string()), "{refused}");
        // Another directory has a lock of its own, made when it is missing.
        take(&dir.path().join("other"), Duration::ZERO).unwrap();
    }

    /// The lock goes with its process, a killed one included, and a program
    /// the process started does not keep it.
    #[test]
    fn a_process_that_dies_leaves_the_directory_free() {
        let dir = TempDir::new().unwrap();
        let mut holder = Holder::start(dir.path());
        assert!(matches!(take(dir.path(), Duration::ZERO), Err(OwnerError::InUse { .. })));
        holder.kill();
        take(dir.path(), DEADLINE).unwrap();
    }

    #[test]
    fn a_new_process_waits_for_an_old_one_that_is_ending() {
        let dir = TempDir::new().unwrap();
        let mut holder = Holder::start(dir.path());
        let ending = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            holder.kill();
            holder
        });
        let started = Instant::now();
        take(dir.path(), DEADLINE).unwrap();
        assert!(started.elapsed() >= Duration::from_millis(300), "{:?}", started.elapsed());
        drop(ending.join().unwrap());
    }

    #[test]
    fn a_lock_file_that_cannot_be_opened_is_an_error() {
        let dir = TempDir::new().unwrap();
        std::fs::create_dir(dir.path().join(OWNER_LOCK_FILE)).unwrap();
        assert!(matches!(take(dir.path(), Duration::ZERO), Err(OwnerError::Lock { .. })));
    }

    #[cfg(unix)]
    #[test]
    fn only_a_file_system_without_locks_is_used_without_one() {
        use rustix::io::Errno;
        let of = |errno: Errno| io::Error::from_raw_os_error(errno.raw_os_error());
        for errno in [Errno::NOLCK, Errno::NOTSUP, Errno::OPNOTSUPP, Errno::NOSYS] {
            assert!(has_no_locks(&of(errno)), "{errno:?}");
        }
        for errno in [Errno::ACCESS, Errno::PERM, Errno::IO, Errno::BADF, Errno::INVAL, Errno::ROFS] {
            assert!(!has_no_locks(&of(errno)), "{errno:?}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn only_a_file_system_without_locks_is_used_without_one() {
        for code in [1, 50] {
            assert!(has_no_locks(&io::Error::from_raw_os_error(code)), "{code}");
        }
        // Access denied, a sharing violation, a lock violation.
        for code in [5, 32, 33] {
            assert!(!has_no_locks(&io::Error::from_raw_os_error(code)), "{code}");
        }
    }
}
