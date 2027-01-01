// SPDX-License-Identifier: GPL-2.0-or-later
//! An X server of a test's own.

#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub struct Server {
    child: Child,
    /// As `DISPLAY` names it.
    pub display: String,
}

impl Server {
    /// A server on the first free display from :90. Other tests look for one at
    /// the same time, in programs of their own: a server that finds its number
    /// taken ends, and the lock file names the one that holds it. `None` without
    /// Xvfb.
    pub fn start(screen: &str) -> Option<Self> {
        for number in 90..200 {
            let lock = format!("/tmp/.X{number}-lock");
            let socket = format!("/tmp/.X11-unix/X{number}");
            if Path::new(&lock).exists() || Path::new(&socket).exists() {
                continue;
            }
            let display = format!(":{number}");
            // Without -noreset the server starts over when its last connection
            // closes, as the one below does that looks whether it is up, and
            // refuses a connection made meanwhile.
            let child = Command::new("Xvfb")
                .args([&display, "-screen", "0", screen, "-nolisten", "tcp", "-noreset"])
                .env_remove("WAYLAND_DISPLAY")
                .env_remove("DISPLAY")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .ok()?;
            let mut server = Self { child, display };
            let until = Instant::now() + Duration::from_secs(20);
            while server.child.try_wait().unwrap().is_none() {
                let holder = std::fs::read_to_string(&lock).unwrap_or_default();
                if holder.trim().parse() == Ok(server.child.id())
                    && x11rb::connect(Some(&server.display)).is_ok()
                {
                    return Some(server);
                }
                assert!(Instant::now() < until, "Xvfb did not answer");
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        None
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // SIGTERM, so that the server removes its socket and lock: a number
        // whose lock stays is not taken again.
        let _ = Command::new("kill").arg(self.child.id().to_string()).status();
        let _ = self.child.wait();
    }
}
