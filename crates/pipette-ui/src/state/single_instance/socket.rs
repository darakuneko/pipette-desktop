// SPDX-License-Identifier: GPL-2.0-or-later
//! The single instance on macOS, on the Unix socket versions 0.5 and 0.6 use
//! there: the running instance listens on it, and a start that can connect
//! sends its directory and arguments, as those versions do, and ends. So a
//! start of this app or of one of them hands over to the other, which also
//! keeps the two from writing one data folder; launches of the same app bundle
//! come to the running one as the reopen event.
//!
//! The socket is in /tmp, which every user of the machine shares: one that
//! another user made is left alone, and a file no one listens on, left by a
//! crash, is replaced. Two starts of this app are kept apart by a lock on a
//! file beside the socket, held as long as the socket is. Versions 0.5 and 0.6
//! take no such lock: they remove a socket that refused them and bind their
//! own, so the socket is looked at again after it was bound.

use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read as _, Write as _};
use std::os::unix::fs::{MetadataExt as _, OpenOptionsExt as _};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

/// How long a start that connected has to send what it sends.
const READ_TIMEOUT: Duration = Duration::from_secs(5);
/// Longer than versions 0.5 and 0.6 take between a refused connection and the
/// removal of the socket, which follow each other at once.
const SETTLE: Duration = Duration::from_millis(100);
/// How often the socket is taken again after another took it.
const ATTEMPTS: u32 = 5;
/// How long the start that holds the lock has to listen.
const OTHER_TIMEOUT: Duration = Duration::from_secs(5);

/// The socket of the app `identifier`, as versions 0.5 and 0.6 name it.
pub(super) fn path_for(identifier: &str) -> PathBuf {
    PathBuf::from(format!("/tmp/{}_si.sock", identifier.replace(['.', '-'], "_")))
}

/// The hold on the socket, which is removed with it: the thread that listens
/// runs until the process ends.
pub struct Listening {
    path: PathBuf,
    /// The socket file that was bound.
    bound: (u64, u64),
    /// Locked until this is dropped.
    _lock: File,
}

impl Drop for Listening {
    fn drop(&mut self) {
        // Not one that another has put in its place.
        if file_at(&self.path) == Some(self.bound) {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// The device and inode of the file at `path`.
fn file_at(path: &Path) -> Option<(u64, u64)> {
    std::fs::symlink_metadata(path).ok().map(|found| (found.dev(), found.ino()))
}

/// What [`take`] found.
// The reasons are read where the socket is claimed, on macOS only.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(super) enum Taken {
    First(Listening, UnboundedReceiver<()>),
    Second,
    Unanswered(String),
    Unavailable(String),
}

/// What a second start sends: its directory, then its arguments.
fn request() -> Vec<u8> {
    let cwd = std::env::current_dir().unwrap_or_default();
    let args: Vec<String> = std::env::args_os().map(|arg| arg.to_string_lossy().into_owned()).collect();
    format!("{}\0\0{}", cwd.to_string_lossy(), args.join("\0")).into_bytes()
}

/// The lock file beside the socket at `path`, locked: `None` while another
/// start of this app holds it. Never removed, so that every start locks the
/// same file.
fn lock_beside(path: &Path) -> std::io::Result<Option<File>> {
    let mut name = path.as_os_str().to_owned();
    name.push(".lock");
    let lock = OpenOptions::new().create(true).truncate(false).write(true).mode(0o600).open(name)?;
    match lock.try_lock() {
        Ok(()) => Ok(Some(lock)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(err)) => Err(err),
    }
}

/// Whether a connection failed because nothing listens at the path: no file,
/// one that no one listens on, or one that is no socket (which macOS tells
/// apart, and Linux refuses).
fn nobody_listens(err: &std::io::Error) -> bool {
    matches!(err.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused)
        || err.raw_os_error() == Some(rustix::io::Errno::NOTSOCK.raw_os_error())
}

/// Connects to whoever listens at `path`; `None` when no one does.
fn connect(path: &Path) -> std::io::Result<Option<UnixStream>> {
    match UnixStream::connect(path) {
        Ok(running) => Ok(Some(running)),
        Err(err) if nobody_listens(&err) => Ok(None),
        Err(err) => Err(err),
    }
}

fn hand_over(mut running: UnixStream) -> Taken {
    match running.write_all(&request()) {
        Ok(()) => Taken::Second,
        Err(err) => Taken::Unanswered(err.to_string()),
    }
}

/// Takes the lock beside `path`. While another start holds it, hands over to
/// that one once it listens. A lock is also free again moments after its
/// holder gave it up, when a program it was starting had a copy of it.
fn lock_or_hand_over(path: &Path) -> Result<File, Taken> {
    let until = Instant::now() + OTHER_TIMEOUT;
    loop {
        match lock_beside(path) {
            Ok(Some(lock)) => return Ok(lock),
            Ok(None) => {}
            Err(err) => return Err(Taken::Unavailable(err.to_string())),
        }
        match connect(path) {
            Ok(Some(running)) => return Err(hand_over(running)),
            Ok(None) if Instant::now() < until => std::thread::sleep(SETTLE),
            Ok(None) => return Err(Taken::Unanswered("another start does not listen".to_owned())),
            Err(err) => return Err(Taken::Unavailable(err.to_string())),
        }
    }
}

/// Listens on the socket at `path`, or hands over to whoever of this user
/// (`uid`) does.
pub(super) fn take(path: &Path, uid: u32) -> Taken {
    take_settling(path, uid, SETTLE)
}

/// [`take`], looking at a bound socket again after `settle`.
fn take_settling(path: &Path, uid: u32, settle: Duration) -> Taken {
    if let Ok(found) = std::fs::symlink_metadata(path)
        && found.uid() != uid
    {
        return Taken::Unavailable(format!("{} is another user's", path.display()));
    }
    let lock = match lock_or_hand_over(path) {
        Ok(lock) => lock,
        Err(taken) => return taken,
    };
    for _ in 0..ATTEMPTS {
        match connect(path) {
            Ok(Some(running)) => return hand_over(running),
            Ok(None) => {}
            Err(err) => return Taken::Unavailable(err.to_string()),
        }
        let _ = std::fs::remove_file(path);
        let listener = match UnixListener::bind(path) {
            Ok(listener) => listener,
            // Bound by an earlier version in between.
            Err(err) if err.kind() == ErrorKind::AddrInUse => continue,
            Err(err) => return Taken::Unavailable(err.to_string()),
        };
        let bound = file_at(path);
        std::thread::sleep(settle);
        // An earlier version may have removed it, to bind its own.
        if let Some(bound) = bound.filter(|bound| file_at(path) == Some(*bound)) {
            return listen(listener, Listening { path: path.to_owned(), bound, _lock: lock });
        }
        std::thread::sleep(SETTLE);
    }
    Taken::Unavailable(format!("{} is taken again and again", path.display()))
}

fn listen(listener: UnixListener, held: Listening) -> Taken {
    let (sender, launches) = unbounded_channel();
    let thread =
        std::thread::Builder::new().name("pipette-instance".into()).spawn(move || serve(&listener, &sender));
    match thread {
        Ok(_) => Taken::First(held, launches),
        Err(err) => Taken::Unavailable(err.to_string()),
    }
}

/// Reports every start that connects, until no one takes the reports. A start
/// is one whatever becomes of what it sends, which changes nothing here.
fn serve(listener: &UnixListener, launches: &UnboundedSender<()>) {
    for connection in listener.incoming() {
        let connection = match connection {
            Ok(connection) => connection,
            Err(err) => {
                log::warn!("a second start was not accepted: {err}");
                continue;
            }
        };
        if launches.send(()).is_err() {
            break;
        }
        drain(connection);
    }
}

/// Reads what a start sends before the connection closes, so that it is not
/// cut off while it writes. macOS refuses the time limit (EINVAL) for a peer
/// that has closed, which then has sent all it will: nothing is read where no
/// limit can be set, so that this never blocks.
fn drain(mut connection: UnixStream) {
    if connection.set_read_timeout(Some(READ_TIMEOUT)).is_ok()
        && let Err(err) = std::io::copy(&mut (&mut connection).take(64 * 1024), &mut std::io::sink())
    {
        log::debug!("what a second start sent was not read: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uid() -> u32 {
        rustix::process::getuid().as_raw()
    }

    fn socket() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("si.sock");
        (dir, path)
    }

    #[test]
    fn the_socket_is_the_one_of_versions_0_5_and_0_6() {
        assert_eq!(path_for(crate::app::APP_ID), Path::new("/tmp/app_pipette_desktop_si.sock"));
    }

    #[test]
    fn a_second_start_hands_over_to_the_first() {
        let (_dir, path) = socket();
        let Taken::First(_held, mut launches) = take(&path, uid()) else { panic!("the first start") };
        assert!(matches!(take(&path, uid()), Taken::Second));
        assert_eq!(launches.blocking_recv(), Some(()));
    }

    #[test]
    fn a_second_start_sends_what_earlier_versions_read() {
        let (_dir, path) = socket();
        let earlier = UnixListener::bind(&path).unwrap();
        let second = std::thread::spawn(move || matches!(take(&path, uid()), Taken::Second));
        let mut sent = String::new();
        earlier.accept().unwrap().0.read_to_string(&mut sent).unwrap();
        assert!(second.join().unwrap());
        let (cwd, args) = sent.split_once("\0\0").unwrap();
        assert_eq!(Path::new(cwd), std::env::current_dir().unwrap());
        assert_eq!(args.split('\0').next(), std::env::args().next().as_deref());
    }

    #[test]
    fn what_a_crash_left_is_replaced_and_the_socket_goes_with_the_hold() {
        let (_dir, path) = socket();
        drop(UnixListener::bind(&path).unwrap());
        assert!(path.exists());
        let Taken::First(held, _launches) = take(&path, uid()) else { panic!("a dead socket") };
        drop(held);
        assert!(!path.exists());
        std::fs::write(&path, "not a socket").unwrap();
        assert!(matches!(take(&path, uid()), Taken::First(..)));
    }

    #[test]
    fn another_users_socket_is_neither_trusted_nor_touched() {
        let (_dir, path) = socket();
        let other = UnixListener::bind(&path).unwrap();
        // This process stands for a user who does not own the file.
        assert!(matches!(take(&path, uid() + 1), Taken::Unavailable(_)));
        assert!(path.exists());
        other.set_nonblocking(true).unwrap();
        assert!(other.accept().is_err(), "no one connected");
    }

    #[test]
    fn two_starts_of_this_app_at_once_leave_one() {
        let (_dir, path) = socket();
        let starts: Vec<_> = (0..4)
            .map(|_| {
                let path = path.clone();
                std::thread::spawn(move || take(&path, uid()))
            })
            .collect();
        let taken: Vec<_> = starts.into_iter().map(|start| start.join().unwrap()).collect();
        let first = taken.iter().filter(|taken| matches!(taken, Taken::First(..))).count();
        let second = taken.iter().filter(|taken| matches!(taken, Taken::Second)).count();
        assert_eq!((first, second), (1, 3));
    }

    /// An earlier version found no socket just before this start bound one: it
    /// removes what is there and binds its own.
    #[test]
    fn a_socket_an_earlier_version_takes_over_is_handed_to() {
        let (_dir, path) = socket();
        let theirs = path.clone();
        let earlier = std::thread::spawn(move || {
            while !theirs.exists() {
                std::thread::sleep(Duration::from_millis(1));
            }
            std::fs::remove_file(&theirs).unwrap();
            let listener = UnixListener::bind(&theirs).unwrap();
            let mut sent = Vec::new();
            listener.accept().unwrap().0.read_to_end(&mut sent).unwrap();
            sent
        });
        // Long enough for a busy machine to run the other side in between.
        assert!(matches!(take_settling(&path, uid(), Duration::from_secs(2)), Taken::Second));
        assert!(!earlier.join().unwrap().is_empty());
        assert!(path.exists(), "theirs is left");
    }

    #[test]
    fn a_hold_does_not_remove_a_socket_put_in_its_place() {
        let (_dir, path) = socket();
        let Taken::First(held, _launches) = take(&path, uid()) else { panic!("the first start") };
        std::fs::remove_file(&path).unwrap();
        let _theirs = UnixListener::bind(&path).unwrap();
        drop(held);
        assert!(path.exists());
    }

    #[test]
    fn a_start_is_reported_without_waiting_for_what_it_sends() {
        let (_dir, path) = socket();
        let Taken::First(_held, mut launches) = take(&path, uid()) else { panic!("the first start") };
        let silent = UnixStream::connect(&path).unwrap();
        let started = Instant::now();
        assert_eq!(launches.blocking_recv(), Some(()));
        assert!(started.elapsed() < READ_TIMEOUT);
        drop(silent);
    }

    #[test]
    fn a_file_that_is_no_socket_has_no_one_listening() {
        let error = |errno: rustix::io::Errno| std::io::Error::from_raw_os_error(errno.raw_os_error());
        for errno in [rustix::io::Errno::NOENT, rustix::io::Errno::CONNREFUSED, rustix::io::Errno::NOTSOCK] {
            assert!(nobody_listens(&error(errno)), "{errno:?}");
        }
        assert!(!nobody_listens(&error(rustix::io::Errno::ACCESS)));
    }
}
