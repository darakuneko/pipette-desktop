// SPDX-License-Identifier: GPL-2.0-or-later
//! Check and download against the fake update server itself
//! (scripts/fake-update/server.ts). It needs the repository's node packages:
//! without them the test does nothing, unless `PIPETTE_REQUIRE_FAKE_UPDATE`
//! is set.

#![allow(clippy::unwrap_used)]

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};

use pipette_update::{Setup, SignatureError, UpdateError, Updater};
use semver::Version;
use url::Url;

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

fn start() -> Option<Server> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    if !root.join("node_modules/tsx").exists() {
        return None;
    }
    // Node itself with tsx's loader, one process: killing it stops the server
    // (the tsx binary would leave its Node child running).
    let mut child = Command::new("node")
        .args(["--import", "tsx", "scripts/fake-update/server.ts"])
        .current_dir(&root)
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let started: serde_json::Value = serde_json::from_str(&line).unwrap();
    Some(Server {
        child,
        url: started["url"].as_str().unwrap().to_owned(),
        pubkey: started["env"]["PIPETTE_DEV_UPDATER_PUBKEY"].as_str().unwrap().to_owned(),
    })
}

/// A control request of the server.
fn control(server: &Server, path: &str, body: &str) {
    let address = server.url.strip_prefix("http://").unwrap();
    let mut stream = TcpStream::connect(address).unwrap();
    write!(
        stream,
        "POST {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
}

#[test]
fn the_fake_server_s_releases_are_taken_and_its_tampered_ones_refused() {
    let Some(server) = start() else {
        assert!(std::env::var_os("PIPETTE_REQUIRE_FAKE_UPDATE").is_none(), "the node packages are missing");
        return;
    };
    let setup = Setup {
        manifest: Url::parse(&format!("{}/manifest.json", server.url)).unwrap(),
        pubkey: server.pubkey.clone(),
        fake_install: None,
    };
    let updater = Updater::new(&setup, Version::new(0, 6, 4), "pipette-test");
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let download = || {
        runtime.block_on(async {
            match updater.check().await? {
                Some(update) => updater.download(&update, &mut |_, _| {}).await.map(Some),
                None => Ok(None),
            }
        })
    };
    // No release yet: the server answers 204.
    assert!(download().unwrap().is_none());

    control(&server, "/__control/release", r#"{"version":"0.7.0"}"#);
    assert_eq!(download().unwrap().unwrap().bytes(), b"pipette fake update 0.7.0\n");

    control(&server, "/__control/release", r#"{"version":"0.7.0","tamper":"signature"}"#);
    assert!(matches!(download(), Err(UpdateError::Signature(SignatureError::Invalid(_)))));

    control(&server, "/__control/release", r#"{"version":"0.7.0","tamper":"version"}"#);
    assert!(matches!(download(), Err(UpdateError::Signature(SignatureError::OtherVersion { .. }))));

    control(&server, "/__control/mode", r#"{"mode":"notJson"}"#);
    assert!(matches!(download(), Err(UpdateError::Manifest(_))));
}
