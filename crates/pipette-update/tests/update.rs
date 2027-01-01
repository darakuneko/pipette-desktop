// SPDX-License-Identifier: GPL-2.0-or-later
//! Check, download and install against a server on the loopback interface
//! serving what tests/fixtures/update.json holds, recorded once: the fake
//! update server's manifest, and signatures made with the test-only key.

#![allow(clippy::unwrap_used)]

use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use pipette_update::install::{AfterInstall, install_and_record};
use pipette_update::{
    RELEASE_PUBKEY, Setup, SignatureError, Update, UpdateError, Updater, Verified, take_failure,
};
use semver::Version;
use serde_json::Value;
use url::Url;

const FIXTURE: &str = include_str!("fixtures/update.json");

fn fixture() -> Value {
    serde_json::from_str(FIXTURE).unwrap()
}

fn text(value: &Value) -> String {
    value.as_str().unwrap().to_owned()
}

/// What the server answers: a status and a body for each path.
#[derive(Default)]
struct Server {
    manifest: Mutex<(u16, String)>,
    requests: Mutex<Vec<String>>,
}

/// A server of `payload` at `/download/…` and of what its manifest is set to
/// at `/manifest.json`.
fn serve(payload: Vec<u8>) -> (String, Arc<Server>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = Arc::new(Server::default());
    let shared = Arc::clone(&server);
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut head = Vec::new();
            let mut byte = [0u8];
            while !head.ends_with(b"\r\n\r\n") {
                if stream.read(&mut byte).unwrap_or(0) == 0 {
                    break;
                }
                head.push(byte[0]);
            }
            let path = String::from_utf8_lossy(&head).split(' ').nth(1).unwrap_or("").to_owned();
            shared.requests.lock().unwrap().push(path.clone());
            let (status, body) = if path == "/manifest.json" {
                let (status, body) = shared.manifest.lock().unwrap().clone();
                (status, body.into_bytes())
            } else if path.starts_with("/download/") {
                (200, payload.clone())
            } else {
                (404, Vec::new())
            };
            let head =
                format!("HTTP/1.1 {status} X\r\nConnection: close\r\nContent-Length: {}\r\n\r\n", body.len());
            let _ = stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(&body));
        }
    });
    (base, server)
}

/// The recorded manifest with its files at `base` and every signature the
/// recorded one called `signature`.
fn manifest(base: &str, signature: &str) -> String {
    let fixture = fixture();
    let mut manifest = fixture["manifest"].clone();
    for entry in manifest["platforms"].as_object_mut().unwrap().values_mut() {
        entry["url"] = text(&entry["url"]).replace("http://127.0.0.1:1", base).into();
        entry["signature"] = fixture["signatures"][signature].clone();
    }
    manifest.to_string()
}

struct Rig {
    server: Arc<Server>,
    base: String,
    setup: Setup,
}

fn rig() -> Rig {
    let fixture = fixture();
    let (base, server) = serve(text(&fixture["payload"]).into_bytes());
    let setup = Setup {
        manifest: Url::parse(&format!("{base}/manifest.json")).unwrap(),
        pubkey: text(&fixture["pubkey"]),
        fake_install: None,
    };
    *server.manifest.lock().unwrap() = (200, manifest(&base, "good"));
    Rig { server, base, setup }
}

fn run<F: Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(future)
}

fn updater(setup: &Setup, current: &str) -> Updater {
    Updater::new(setup, Version::parse(current).unwrap(), "pipette-test")
}

fn check(setup: &Setup, current: &str) -> Result<Option<Update>, UpdateError> {
    run(updater(setup, current).check())
}

fn download(setup: &Setup) -> Result<Verified, UpdateError> {
    let updater = updater(setup, "0.6.4");
    run(async {
        let update = updater.check().await?.unwrap();
        updater.download(&update, &mut |_, _| {}).await
    })
}

#[test]
fn a_newer_version_is_offered_downloaded_and_verified() {
    let rig = rig();
    let updater = updater(&rig.setup, "0.6.4");
    let update = run(updater.check()).unwrap().unwrap();
    assert_eq!((update.version.as_str(), update.current_version.as_str()), ("0.7.0", "0.6.4"));
    let mut told = Vec::new();
    let verified =
        run(updater.download(&update, &mut |received, length| told.push((received, length)))).unwrap();
    let payload = text(&fixture()["payload"]);
    assert_eq!(verified.version(), "0.7.0");
    assert_eq!(verified.bytes(), payload.as_bytes());
    let size = payload.len() as u64;
    assert_eq!(told.last(), Some(&(size, Some(size))));
}

#[test]
fn nothing_is_offered_to_the_same_or_a_newer_version() {
    let rig = rig();
    for current in ["0.7.0", "0.7.1", "1.0.0-beta.1"] {
        assert_eq!(check(&rig.setup, current).unwrap(), None, "{current}");
    }
    // A pre-release is older than its release.
    assert!(check(&rig.setup, "0.7.0-beta.1").unwrap().is_some());
    *rig.server.manifest.lock().unwrap() = (204, String::new());
    assert_eq!(check(&rig.setup, "0.6.4").unwrap(), None);
}

#[test]
fn a_server_that_does_not_give_a_manifest_is_an_error() {
    let rig = rig();
    *rig.server.manifest.lock().unwrap() = (404, String::new());
    assert!(matches!(check(&rig.setup, "0.6.4"), Err(UpdateError::Status(404))));
    *rig.server.manifest.lock().unwrap() = (200, "<html>".to_owned());
    assert!(matches!(check(&rig.setup, "0.6.4"), Err(UpdateError::Manifest(_))));
}

#[test]
fn a_file_is_refused_unless_it_is_signed_for_the_announced_version() {
    let rig = rig();
    let refused = |signature: &str| {
        *rig.server.manifest.lock().unwrap() = (200, manifest(&rig.base, signature));
        match download(&rig.setup) {
            Err(UpdateError::Signature(err)) => err,
            other => panic!("{signature}: {other:?}"),
        }
    };
    assert!(matches!(refused("otherBytes"), SignatureError::Invalid(_)));
    assert!(matches!(refused("otherVersion"), SignatureError::OtherVersion { .. }));
    assert!(matches!(refused("noVersion"), SignatureError::NoVersion));
    *rig.server.manifest.lock().unwrap() = (200, manifest(&rig.base, "prefixedVersion"));
    assert!(download(&rig.setup).is_ok());
}

#[test]
fn a_file_signed_with_the_test_key_is_refused_by_the_release_key() {
    let rig = rig();
    let release = Setup { pubkey: RELEASE_PUBKEY.to_owned(), ..rig.setup.clone() };
    assert!(matches!(download(&release), Err(UpdateError::Signature(SignatureError::Invalid(_)))));
}

#[test]
fn a_loopback_manifest_cannot_send_the_download_elsewhere() {
    let rig = rig();
    *rig.server.manifest.lock().unwrap() = (200, manifest("http://192.0.2.1", "good"));
    let err = download(&rig.setup).unwrap_err();
    assert!(matches!(err, UpdateError::Request(pipette_net::HttpError::Refused(_))), "{err}");
}

#[test]
fn a_fake_install_ends_the_program_and_records_the_update() {
    let mut rig = rig();
    let dir = tempfile::tempdir().unwrap();
    let record = dir.path().join("installed.json");
    rig.setup.fake_install = Some(record.clone());
    let verified = download(&rig.setup).unwrap();
    assert_eq!(install_and_record(&rig.setup, &verified, dir.path()), AfterInstall::Exit);
    assert!(std::fs::read_to_string(record).unwrap().contains("0.7.0"));
    assert_eq!(take_failure(dir.path()), None);
}

/// The install on Linux, in a process that runs as an AppImage does: this
/// test binary again, with its directory as the mount and a file of the
/// test's as the image.
#[cfg(target_os = "linux")]
mod appimage {
    use std::process::Command;

    use pipette_update::install::Relaunch;

    use super::*;

    const DIRECTORY: &str = "PIPETTE_TEST_UPDATE_DIR";
    const MANIFEST: &str = "PIPETTE_TEST_UPDATE_MANIFEST";

    #[test]
    fn an_appimage_is_replaced_and_started_again() {
        let rig = rig();
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("Pipette.AppImage");
        std::fs::write(&image, "old image").unwrap();
        let program = std::env::current_exe().unwrap();
        let output = Command::new(&program)
            .args(["--exact", "appimage::installs_in_the_child", "--ignored", "--test-threads=1"])
            .env("APPIMAGE", &image)
            .env("APPDIR", program.parent().unwrap())
            .env(DIRECTORY, dir.path())
            .env(MANIFEST, rig.setup.manifest.as_str())
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success() && stdout.contains("1 passed"), "{stdout}");
        assert_eq!(std::fs::read_to_string(&image).unwrap(), text(&fixture()["payload"]));
    }

    #[test]
    #[ignore = "run by an_appimage_is_replaced_and_started_again"]
    fn installs_in_the_child() {
        let dir = std::path::PathBuf::from(std::env::var_os(DIRECTORY).unwrap());
        let setup = Setup {
            manifest: Url::parse(&std::env::var(MANIFEST).unwrap()).unwrap(),
            pubkey: text(&fixture()["pubkey"]),
            fake_install: None,
        };
        let verified = download(&setup).unwrap();
        let after = install_and_record(&setup, &verified, &dir);
        assert_eq!(take_failure(&dir), None);
        let program = std::env::var_os("APPIMAGE").unwrap().into();
        let args = std::env::args_os().skip(1).collect();
        assert_eq!(after, AfterInstall::Relaunch(Relaunch { program, args }));
    }

    #[test]
    fn outside_an_appimage_the_install_fails_and_says_so_at_the_next_start() {
        let rig = rig();
        let dir = tempfile::tempdir().unwrap();
        let verified = download(&rig.setup).unwrap();
        assert_eq!(install_and_record(&rig.setup, &verified, dir.path()), AfterInstall::Exit);
        let failure = take_failure(dir.path()).unwrap();
        assert_eq!((failure.version.as_str(), failure.backup_path), ("0.7.0", None));
    }
}
