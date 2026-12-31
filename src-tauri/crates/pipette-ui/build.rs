// SPDX-License-Identifier: GPL-2.0-or-later
//
// The app's version is the one of package.json, and the built-in English pack
// is as old as english.json. The development tools are
// refused in the release profile, which `cfg(release_profile)` marks.

include!("src/state/release_gate.rs");

const PACKAGE_JSON: &str = "../../../package.json";
/// Shown as the time of the built-in English pack.
const ENGLISH_JSON: &str = "../../../src/renderer/i18n/locales/english.json";

fn main() {
    println!("cargo:rerun-if-changed=src/state/release_gate.rs");
    println!("cargo:rerun-if-changed={PACKAGE_JSON}");
    println!("cargo:rerun-if-changed={ENGLISH_JSON}");
    let modified = std::fs::metadata(ENGLISH_JSON).and_then(|meta| meta.modified()).ok();
    let ms =
        modified.and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok()).map(|age| age.as_millis());
    println!("cargo:rustc-env=PIPETTE_ENGLISH_MODIFIED_MS={}", ms.unwrap_or_default());
    // Set by Cargo for the crate being built, so they follow its features.
    let dev_tools = std::env::var_os("CARGO_FEATURE_DEV_TOOLS").is_some();
    let profile = std::env::var("PROFILE").unwrap_or_default();
    println!("cargo:rustc-check-cfg=cfg(release_profile)");
    if profile == "release" {
        println!("cargo:rustc-cfg=release_profile");
    }
    if let Some(refusal) = refused_dev_tools(dev_tools, &profile) {
        eprintln!("{refusal}");
        std::process::exit(1);
    }
    match std::fs::read_to_string(PACKAGE_JSON).ok().as_deref().and_then(version_of) {
        Some(version) => println!("cargo:rustc-env=PIPETTE_APP_VERSION={version}"),
        None => {
            eprintln!("no version in {PACKAGE_JSON}");
            std::process::exit(1);
        }
    }
}

/// The value of the top-level `"version"` line of package.json.
fn version_of(package_json: &str) -> Option<&str> {
    let line = package_json.lines().find(|line| line.starts_with("  \"version\":"))?;
    line.split('"').nth(3)
}
