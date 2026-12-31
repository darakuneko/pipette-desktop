// SPDX-License-Identifier: GPL-2.0-or-later
//! The single instance on macOS, on the Unix socket the Tauri app uses there
//! (tauri-plugin-single-instance): the running instance listens on it, and a
//! start that can connect sends its directory and arguments, as that plugin
//! does, and ends. So a start of either app hands over to the other, which
//! also keeps the two from writing one data folder; launches of the same app
//! bundle come to the running one as the reopen event.
//!
//! The socket is in /tmp, which every user of the machine shares: one that
//! another user made is left alone, and a file no one listens on, left by a
//! crash, is replaced.

use std::io::{ErrorKind, Read as _, Write as _};
use std::os::unix::fs::MetadataExt as _;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

/// How long a start that connected has to send what it sends.
const READ_TIMEOUT: Duration = Duration::from_secs(5);

/// The socket of the app `identifier`, as the plugin names it.
pub(super) fn path_for(identifier: &str) -> PathBuf {
    PathBuf::from(format!("/tmp/{}_si.sock", identifier.replace(['.', '-'], "_")))
}

/// The hold on the socket, which is removed with it: the thread that listens
/// runs until the process ends.
pub struct Listening {
    path: PathBuf,
}

impl Drop for Listening {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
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

/// Listens on the socket at `path`, or hands over to whoever of this user
/// (`uid`) does.
pub(super) fn take(path: &Path, uid: u32) -> Taken {
    if let Ok(found) = std::fs::symlink_metadata(path)
        && found.uid() != uid
    {
        return Taken::Unavailable(format!("{} is another user's", path.display()));
    }
    match UnixStream::connect(path) {
        Ok(mut running) => match running.write_all(&request()) {
            Ok(()) => Taken::Second,
            Err(err) => Taken::Unanswered(err.to_string()),
        },
        // No file, or one that no one listens on.
        Err(err) if matches!(err.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused) => {
            let _ = std::fs::remove_file(path);
            listen(path)
        }
        Err(err) => Taken::Unavailable(err.to_string()),
    }
}

fn listen(path: &Path) -> Taken {
    let listener = match UnixListener::bind(path) {
        Ok(listener) => listener,
        Err(err) => return Taken::Unavailable(err.to_string()),
    };
    let held = Listening { path: path.to_owned() };
    let (sender, launches) = unbounded_channel();
    let thread =
        std::thread::Builder::new().name("pipette-instance".into()).spawn(move || serve(&listener, &sender));
    match thread {
        Ok(_) => Taken::First(held, launches),
        Err(err) => Taken::Unavailable(err.to_string()),
    }
}

/// Reports every start that connects, until no one takes the reports.
fn serve(listener: &UnixListener, launches: &UnboundedSender<()>) {
    for connection in listener.incoming() {
        let read = connection.and_then(|mut connection| {
            connection.set_read_timeout(Some(READ_TIMEOUT))?;
            // What a second start was run with changes nothing here.
            std::io::copy(&mut (&mut connection).take(64 * 1024), &mut std::io::sink())
        });
        match read {
            Ok(_) => {
                if launches.send(()).is_err() {
                    break;
                }
            }
            Err(err) => log::warn!("a second start was not answered: {err}"),
        }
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
    fn the_socket_is_the_one_of_the_tauri_app() {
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
    fn a_second_start_sends_what_the_plugin_reads() {
        let (_dir, path) = socket();
        let tauri = UnixListener::bind(&path).unwrap();
        let second = std::thread::spawn(move || matches!(take(&path, uid()), Taken::Second));
        let mut sent = String::new();
        tauri.accept().unwrap().0.read_to_string(&mut sent).unwrap();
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
}
