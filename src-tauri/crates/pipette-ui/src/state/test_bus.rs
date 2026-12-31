// SPDX-License-Identifier: GPL-2.0-or-later
//! A bus daemon of a test's own, which starts no service: nothing of the
//! desktop's is reached from it.

use std::io::{BufRead as _, BufReader};
use std::process::{Child, Command, Stdio};

pub(super) struct TestBus {
    daemon: Child,
    pub(super) address: String,
    _config: tempfile::TempDir,
}

const CONFIG: &str = "<busconfig><type>session</type><listen>unix:tmpdir=/tmp</listen><auth>EXTERNAL</auth>\
    <policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/><allow eavesdrop=\"true\"/>\
    <allow own=\"*\"/></policy></busconfig>";

impl TestBus {
    pub(super) fn start() -> Self {
        let config = tempfile::TempDir::new().unwrap();
        let file = config.path().join("bus.conf");
        std::fs::write(&file, CONFIG).unwrap();
        let mut daemon = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", file.display()))
            .args(["--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("dbus-daemon runs");
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().unwrap()).read_line(&mut address).unwrap();
        Self { daemon, address: address.trim().to_owned(), _config: config }
    }
}

impl Drop for TestBus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}
