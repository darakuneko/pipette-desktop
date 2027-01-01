// SPDX-License-Identifier: GPL-2.0-or-later
//! Sets `PIPETTE_APP_VERSION` to the app's version (package.json's, which
//! the app and its packages take too), so the sidecar reports the version of
//! the app it ships with rather than the workspace's.

fn main() {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../package.json");
    println!("cargo:rerun-if-changed={}", manifest.display());
    let text = std::fs::read_to_string(&manifest).expect("package.json is readable");
    let package: serde_json::Value = serde_json::from_str(&text).expect("package.json is JSON");
    let version = package["version"].as_str().expect("package.json has a version");
    println!("cargo:rustc-env=PIPETTE_APP_VERSION={version}");
}
