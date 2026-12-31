// SPDX-License-Identifier: GPL-2.0-or-later
//! The in-app update against the fake update server
//! (scripts/fake-update/server.ts): the check at the start and of the About
//! tab, skipping a version, the install through the quit, and the note after
//! a failed one. The tests need the repository's node packages: without them
//! they do nothing, unless `PIPETTE_REQUIRE_FAKE_UPDATE` is set.

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;

use gpui_kit::TestAppContext;
use pipette_ui::state::updates::{self, STARTUP_DELAY};
use pipette_ui::state::{self, settings_notices};
#[cfg(unix)]
use pipette_update::install::{AfterInstall, Relaunch};
use pipette_update::{Setup, UpdateErrorCode, UpdateFailure, write_failure};
use url::Url;

use crate::rig::{Rig, set_notices, start};

const NOTICES: &str = r#"{"notifications":[{"title":"Hello","body":"A new release.","type":"info","publishedAt":"2026-10-05T00:00:00Z"}]}"#;
const NEW: &str = "99.0.0";

struct Server {
    child: Child,
    url: String,
    pubkey: String,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn server() -> Option<Server> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    // Node itself with tsx's loader, one process: killing it stops the server
    // (the tsx binary would leave its Node child running).
    let started = root.join("node_modules/tsx").exists().then(|| {
        Command::new("node")
            .args(["--import", "tsx", "scripts/fake-update/server.ts"])
            .current_dir(&root)
            .stdout(Stdio::piped())
            .spawn()
    });
    let Some(Ok(mut child)) = started else {
        assert!(
            std::env::var_os("PIPETTE_REQUIRE_FAKE_UPDATE").is_none(),
            "node or its packages are missing"
        );
        return None;
    };
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let said: serde_json::Value = serde_json::from_str(&line).unwrap();
    Some(Server {
        child,
        url: said["url"].as_str().unwrap().to_owned(),
        pubkey: said["env"]["PIPETTE_DEV_UPDATER_PUBKEY"].as_str().unwrap().to_owned(),
    })
}

impl Server {
    /// The answer to a request of `method` for `path` with `body`.
    fn ask(&self, method: &str, path: &str, body: &str) -> String {
        let address = self.url.strip_prefix("http://").unwrap();
        let mut stream = TcpStream::connect(address).unwrap();
        write!(
            stream,
            "{method} {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
        answer
    }

    fn release(&self, version: &str, tamper: &str) {
        let body = format!(r#"{{"version":"{version}","tamper":"{tamper}"}}"#);
        self.ask("POST", "/__control/release", &body);
    }

    /// How often the manifest was asked for.
    fn checks(&self) -> usize {
        self.ask("GET", "/__control/requests", "").matches("/manifest.json").count()
    }

    fn setup(&self, record: &Path) -> Setup {
        Setup {
            manifest: Url::parse(&format!("{}/manifest.json", self.url)).unwrap(),
            pubkey: self.pubkey.clone(),
            fake_install: Some(record.to_path_buf()),
        }
    }
}

/// Points `rig`'s app at the server, with installs recorded in the file the
/// answer names.
fn point(cx: &mut TestAppContext, rig: &Rig, server: &Server) -> PathBuf {
    let record = rig.user_data().join("installed.json");
    let setup = server.setup(&record);
    cx.update(|cx| updates::model(cx).update(cx, |model, _| model.set_setup(setup)));
    record
}

/// The start's notices, which the check waits for.
fn notices(cx: &mut TestAppContext, answer: Result<&'static str, ()>) {
    cx.update(|cx| {
        set_notices(cx, answer);
        settings_notices::fetch_at_startup(cx);
    });
}

fn after_the_delay(cx: &mut TestAppContext, rig: &Rig) {
    for _ in 0..3 {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    cx.executor().advance_clock(STARTUP_DELAY);
    rig.frame(cx);
}

fn open_about(cx: &mut TestAppContext, rig: &Rig) {
    rig.click(cx, "settings-button");
    rig.click(cx, "settings-tab-about");
    rig.click_in(cx, "settings-panel", "about-update-check");
    rig.wait(cx, "the answer of the check", |rig, cx| {
        rig.exists(cx, "about-update-result") && !rig.label(cx, "about-update-result").ends_with('…')
    });
}

fn quit_finished(cx: &mut TestAppContext) -> bool {
    cx.update(|cx| state::quit_finished(cx))
}

#[gpui_kit::test]
fn a_new_version_is_offered_after_the_start_and_skipping_it_is_remembered(cx: &mut TestAppContext) {
    let Some(server) = server() else { return };
    server.release(NEW, "none");
    let rig = start(cx, "");
    point(cx, &rig, &server);
    notices(cx, Err(()));
    rig.frame(cx);
    // Not before the delay.
    assert!(!rig.exists(cx, "update-modal"));
    after_the_delay(cx, &rig);
    rig.wait_for(cx, "update-modal-skip");
    assert!(rig.label(cx, "update-modal-message").contains(NEW));
    rig.click(cx, "update-modal-skip");
    rig.wait(cx, "the mark", |rig, _| rig.config()["updateSkippedVersion"].as_str() == Some(NEW));
    assert!(!rig.exists(cx, "update-modal"));

    // The About tab still offers it, without the skip.
    open_about(cx, &rig);
    assert!(rig.label(cx, "about-update-result").contains("skipped"));
    rig.click_in(cx, "settings-panel", "about-update-open");
    assert!(rig.exists(cx, "update-modal-install"));
    assert!(!rig.exists(cx, "update-modal-skip"));
    rig.click(cx, "update-modal-later");
    assert!(!rig.exists(cx, "update-modal"));
    assert!(rig.exists(cx, "settings-tab-about"), "Settings stays open");
}

#[gpui_kit::test]
fn a_skipped_version_is_not_offered_at_the_start(cx: &mut TestAppContext) {
    let Some(server) = server() else { return };
    server.release(NEW, "none");
    let rig = start(cx, &format!(r#"{{"updateSkippedVersion":"{NEW}"}}"#));
    point(cx, &rig, &server);
    notices(cx, Err(()));
    after_the_delay(cx, &rig);
    rig.wait(cx, "the check", |_, _| server.checks() == 1);
    for _ in 0..10 {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    rig.frame(cx);
    assert!(!rig.exists(cx, "update-modal"));
}

#[gpui_kit::test]
fn the_update_waits_for_the_notices_to_be_closed(cx: &mut TestAppContext) {
    let Some(server) = server() else { return };
    server.release(NEW, "none");
    let rig = start(cx, "");
    point(cx, &rig, &server);
    notices(cx, Ok(NOTICES));
    rig.wait_for(cx, "notification-modal-close");
    after_the_delay(cx, &rig);
    assert!(!rig.exists(cx, "update-modal"));
    assert_eq!(server.checks(), 0);
    rig.click(cx, "notification-modal-close");
    after_the_delay(cx, &rig);
    rig.wait_for(cx, "update-modal-install");
}

#[gpui_kit::test]
fn the_failure_the_last_update_left_is_shown_instead_of_a_check(cx: &mut TestAppContext) {
    let Some(server) = server() else { return };
    server.release(NEW, "none");
    let rig = start(cx, "");
    point(cx, &rig, &server);
    let failure = UpdateFailure {
        version: NEW.to_owned(),
        code: UpdateErrorCode::PreviousAppNotRestored,
        release_url: "https://example.invalid/releases/v99".to_owned(),
        backup_path: Some("/home/u/Pipette (previous version).app".to_owned()),
    };
    write_failure(rig.user_data(), &failure);
    notices(cx, Err(()));
    after_the_delay(cx, &rig);
    rig.wait_for(cx, "update-modal-error");
    assert!(rig.label(cx, "update-modal-error").contains("Pipette (previous version).app"));
    assert!(!rig.exists(cx, "update-modal-install"));
    assert_eq!(server.checks(), 0);
    rig.click(cx, "update-modal-close");
    assert!(!rig.exists(cx, "update-modal"));
    assert!(!rig.user_data().join("local/update-failed.json").exists());
}

#[gpui_kit::test]
fn an_update_is_installed_after_the_quit_sequence(cx: &mut TestAppContext) {
    let Some(server) = server() else { return };
    server.release(NEW, "none");
    let rig = start(cx, "");
    let record = point(cx, &rig, &server);
    open_about(cx, &rig);
    rig.click_in(cx, "settings-panel", "about-update-open");
    assert!(!record.exists());
    rig.click(cx, "update-modal-install");
    rig.wait(cx, "the quit", |_, cx| quit_finished(cx));
    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&record).unwrap()).unwrap();
    assert_eq!(written["version"], NEW);
    rig.frame(cx);
    assert!(rig.exists(cx, "update-modal-restarting"));
    assert!(!rig.exists(cx, "update-modal-close"));
}

#[gpui_kit::test]
fn a_file_that_does_not_verify_is_told_and_nothing_quits(cx: &mut TestAppContext) {
    let Some(server) = server() else { return };
    server.release(NEW, "signature");
    let rig = start(cx, "");
    let record = point(cx, &rig, &server);
    open_about(cx, &rig);
    rig.click_in(cx, "settings-panel", "about-update-open");
    rig.click(cx, "update-modal-install");
    rig.wait_for(cx, "update-modal-error");
    assert_eq!(
        rig.label(cx, "update-modal-error"),
        "The update could not be verified, so it was not installed."
    );
    assert_eq!(rig.label(cx, "update-modal-install"), "Try again");
    assert!(!record.exists() && !quit_finished(cx));
    // Once the release is right, a new check finds it and it installs.
    server.release(NEW, "none");
    rig.click(cx, "update-modal-close");
    rig.click_in(cx, "settings-panel", "about-update-check");
    rig.wait(cx, "the answer of the check", |rig, cx| rig.exists(cx, "about-update-open"));
    rig.click_in(cx, "settings-panel", "about-update-open");
    rig.click(cx, "update-modal-install");
    rig.wait(cx, "the quit", |_, cx| quit_finished(cx));
    assert!(record.exists());
}

#[gpui_kit::test]
fn a_program_that_cannot_be_replaced_is_told_at_once_and_stays(cx: &mut TestAppContext) {
    let Some(server) = server() else { return };
    server.release(NEW, "none");
    let rig = start(cx, "");
    let record = point(cx, &rig, &server);
    let denied: updates::Check =
        Arc::new(|_| Err(pipette_update::UpdateError::Io(std::io::ErrorKind::PermissionDenied.into())));
    cx.update(|cx| updates::model(cx).update(cx, |model, _| model.set_check(denied)));
    open_about(cx, &rig);
    rig.click_in(cx, "settings-panel", "about-update-open");
    rig.click(cx, "update-modal-install");
    rig.wait_for(cx, "update-modal-error");
    assert_eq!(rig.label(cx, "update-modal-error"), "Pipette cannot write to the folder it is installed in.");
    assert!(rig.exists(cx, "update-modal-release-link"));
    assert!(!record.exists() && !quit_finished(cx));
    assert!(!server.ask("GET", "/__control/requests", "").contains("/download/"), "it was downloaded");
}

/// Writes a file when dropped: stands for the single instance.
#[cfg(unix)]
struct Given(PathBuf);

#[cfg(unix)]
impl Drop for Given {
    fn drop(&mut self) {
        std::fs::write(&self.0, b"").unwrap();
    }
}

#[cfg(unix)]
#[gpui_kit::test]
fn the_new_program_is_started_once_the_single_instance_is_given_up(cx: &mut TestAppContext) {
    let Some(server) = server() else { return };
    server.release(NEW, "none");
    let rig = start(cx, "");
    point(cx, &rig, &server);
    let given = rig.user_data().join("given-up");
    let started = rig.user_data().join("started");
    let script = format!("test -e '{}' && : > '{}'", given.display(), started.display());
    cx.update(|cx| {
        state::hold_until_relaunch(Given(given.clone()), cx);
        let install: updates::Install = Arc::new(move |_, _, _| {
            AfterInstall::Relaunch(Relaunch {
                program: "/bin/sh".into(),
                args: vec!["-c".into(), script.clone().into()],
            })
        });
        updates::model(cx).update(cx, |model, _| {
            model.set_install(install);
            let mut setup = server.setup(Path::new("unused"));
            setup.fake_install = None;
            model.set_setup(setup);
        });
    });
    open_about(cx, &rig);
    rig.click_in(cx, "settings-panel", "about-update-open");
    assert!(!given.exists());
    rig.click(cx, "update-modal-install");
    rig.wait(cx, "the new program", |_, _| started.exists());
    assert!(quit_finished(cx));
}
