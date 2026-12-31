// SPDX-License-Identifier: GPL-2.0-or-later
//! The program started from Cargo's target directory: it keeps its data in a
//! directory of its own, never the shipped app's, and in the one
//! `PIPETTE_USER_DATA_DIR` names when set.
//!
//! Each start has a home of its own, only the virtual keyboard, no session
//! bus and no route off this machine. The test that lets the program run
//! needs a private X server and is skipped where Xvfb is not installed.

#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use tempfile::TempDir;
use x11rb::rust_connection::RustConnection;

/// The program with `home` for all the directories it could take a default
/// from, and nothing of this desktop.
fn program(home: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_pipette"));
    for name in
        ["DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET", "PIPETTE_USER_DATA_DIR", "APPIMAGE", "APPDIR"]
    {
        command.env_remove(name);
    }
    for (name, dir) in [
        ("HOME", "home"),
        ("XDG_CONFIG_HOME", "config"),
        ("XDG_DATA_HOME", "data"),
        ("XDG_CACHE_HOME", "cache"),
        ("XDG_RUNTIME_DIR", "runtime"),
    ] {
        std::fs::create_dir_all(home.join(dir)).unwrap();
        command.env(name, home.join(dir));
    }
    command.env("PIPETTE_VIRTUAL_DEVICE", "only").env("PIPETTE_E2E", "1");
    // Not left unset: a client would start a bus of its own.
    command.env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent");
    for name in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"] {
        command.env(name, "http://127.0.0.1:9");
    }
    command.stdout(Stdio::null());
    command
}

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Whether the X server of `display` is `server`: the lock file holds the
/// process id of the server that has the display, which another test may have
/// taken between the look and the start.
fn has(display: u32, server: &Running) -> bool {
    std::fs::read_to_string(format!("/tmp/.X{display}-lock"))
        .is_ok_and(|lock| lock.trim() == server.0.id().to_string())
}

/// An X server on the first free display from :90.
fn x_server() -> Option<(Running, String)> {
    for number in 90..200 {
        if Path::new(&format!("/tmp/.X11-unix/X{number}")).exists()
            || Path::new(&format!("/tmp/.X{number}-lock")).exists()
        {
            continue;
        }
        let display = format!(":{number}");
        // Without -noreset the server starts over when its last connection
        // closes, as the one below does that looks whether it is up, and
        // refuses a connection made meanwhile.
        let child = Command::new("Xvfb")
            .args([&display, "-screen", "0", "1440x1024x24", "-nolisten", "tcp", "-noreset"])
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("DISPLAY")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut server = Running(child);
        let until = Instant::now() + Duration::from_secs(20);
        while !(has(number, &server) && RustConnection::connect(Some(&display)).is_ok()) {
            if server.0.try_wait().unwrap().is_some() {
                break;
            }
            assert!(Instant::now() < until, "Xvfb did not answer");
            std::thread::sleep(Duration::from_millis(50));
        }
        if server.0.try_wait().unwrap().is_none() {
            return Some((server, display));
        }
    }
    None
}

/// Starts the program and waits until it has taken `dir` as its data
/// directory.
fn runs_on(command: &mut Command, dir: &Path) -> Running {
    let mut program = Running(command.spawn().expect("the program runs"));
    // The log is started once the directory is taken.
    let taken = dir.join("logs");
    let until = Instant::now() + Duration::from_secs(60);
    while !taken.exists() {
        if let Some(status) = program.0.try_wait().unwrap() {
            panic!("the program ended with {status} before taking {}", dir.display());
        }
        assert!(Instant::now() < until, "{} was not taken", dir.display());
        std::thread::sleep(Duration::from_millis(50));
    }
    program
}

#[test]
fn a_program_of_ones_own_never_opens_the_shipped_apps_data() {
    let Some((_server, display)) = x_server() else {
        assert!(std::env::var_os("PIPETTE_REQUIRE_XVFB").is_none(), "Xvfb is not installed");
        return;
    };
    let home = TempDir::new().unwrap();
    let shipped = home.path().join("config/pipette-desktop");
    std::fs::create_dir_all(&shipped).unwrap();
    std::fs::write(shipped.join("config.json"), r#"{"language":"builtin:en"}"#).unwrap();

    let own = home.path().join("config/app.pipette.desktop");
    runs_on(program(home.path()).env("DISPLAY", &display), &own);
    let entries: Vec<_> =
        std::fs::read_dir(&shipped).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    assert_eq!(entries, ["config.json"], "the shipped app's directory was written to");

    let named = home.path().join("named");
    runs_on(program(home.path()).env("DISPLAY", &display).env("PIPETTE_USER_DATA_DIR", &named), &named);
}

#[test]
fn a_relative_data_directory_is_refused() {
    let home = TempDir::new().unwrap();
    // No display: the program ends before it would need one.
    let output = program(home.path())
        .env("PIPETTE_USER_DATA_DIR", "relative")
        .current_dir(home.path())
        .output()
        .expect("the program runs");
    assert_eq!(output.status.code(), Some(1));
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains("PIPETTE_USER_DATA_DIR must be an absolute path"), "{error}");
    assert!(!home.path().join("relative").exists());
}

/// The variable `name` in the environment `program` was last started with.
fn environment(program: &Running, name: &str) -> Option<String> {
    let environ = std::fs::read(format!("/proc/{}/environ", program.0.id())).unwrap();
    let prefix = format!("{name}=");
    environ
        .split(|byte| *byte == 0)
        .find_map(|entry| entry.strip_prefix(prefix.as_bytes()))
        .map(|value| String::from_utf8(value.to_vec()).unwrap())
}

#[test]
fn an_appimage_started_by_an_older_one_drops_what_points_into_it() {
    let Some((_server, display)) = x_server() else {
        assert!(std::env::var_os("PIPETTE_REQUIRE_XVFB").is_none(), "Xvfb is not installed");
        return;
    };
    let home = TempDir::new().unwrap();
    // The directory of the program stands for the image's mount.
    let mount = Path::new(env!("CARGO_BIN_EXE_pipette")).parent().unwrap();
    let data = home.path().join("data-dir");
    let program = runs_on(
        program(home.path())
            .env("DISPLAY", &display)
            .env("PIPETTE_USER_DATA_DIR", &data)
            .env("APPIMAGE", home.path().join("Pipette.AppImage"))
            .env("APPDIR", mount)
            .env("XDG_DATA_DIRS", "/tmp/.mount_PipettOLD/usr/share:/usr/share")
            .env("GTK_DATA_PREFIX", "/tmp/.mount_PipettOLD")
            .env("GTK_THEME", "Adwaita:light"),
        &data,
    );
    assert_eq!(environment(&program, "XDG_DATA_DIRS").as_deref(), Some("/usr/share"));
    assert_eq!(environment(&program, "GTK_DATA_PREFIX"), None);
    assert_eq!(environment(&program, "GTK_THEME"), None);
    assert_eq!(environment(&program, "PIPETTE_VIRTUAL_DEVICE").as_deref(), Some("only"));
}
