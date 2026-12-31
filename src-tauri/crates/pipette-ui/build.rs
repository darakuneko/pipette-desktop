// SPDX-License-Identifier: GPL-2.0-or-later
//
// The app's version is the one of package.json, and the built-in English pack
// is as old as english.json. The development tools are
// refused in the release profile, which `cfg(release_profile)` marks. A
// Windows program gets its icon and version information.

include!("src/state/release_gate.rs");
include!("src/windows_resource.rs");

const PACKAGE_JSON: &str = "../../../package.json";
/// The bundle's publisher and copyright line.
const TAURI_CONF: &str = "../../tauri.conf.json";
const ICON: &str = "../../../build/icon.ico";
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
    let package_json = std::fs::read_to_string(PACKAGE_JSON).unwrap_or_default();
    let Some(version) = version_of(&package_json) else {
        eprintln!("no version in {PACKAGE_JSON}");
        std::process::exit(1);
    };
    println!("cargo:rustc-env=PIPETTE_APP_VERSION={version}");
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        windows_resource(version);
    }
}

/// Compiles the resource script into the program. On a Windows host a failure
/// stops the build; elsewhere (a check for Windows) there may be no resource
/// compiler.
fn windows_resource(version: &str) {
    println!("cargo:rerun-if-changed=src/windows_resource.rs");
    println!("cargo:rerun-if-changed={TAURI_CONF}");
    println!("cargo:rerun-if-changed={ICON}");
    let stop = |message: String| -> ! {
        eprintln!("{message}");
        std::process::exit(1);
    };
    let config = std::fs::read_to_string(TAURI_CONF).unwrap_or_default();
    let (Some(company), Some(copyright)) = (string_of(&config, "publisher"), string_of(&config, "copyright"))
    else {
        stop(format!("no publisher and copyright in {TAURI_CONF}"));
    };
    let icon = std::path::absolute(ICON).unwrap_or_else(|err| stop(format!("{ICON}: {err}")));
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap_or_default()).join("pipette.rc");
    let script = resource_script(version, &icon.to_string_lossy(), company, copyright);
    std::fs::write(&out, script).unwrap_or_else(|err| stop(format!("{}: {err}", out.display())));
    let compiled = embed_resource::compile_for(&out, ["pipette"], embed_resource::NONE);
    let on_windows = std::env::var("HOST").is_ok_and(|host| host.contains("windows"));
    let result = if on_windows { compiled.manifest_required() } else { compiled.manifest_optional() };
    if let Err(err) = result {
        stop(format!("the Windows resource did not compile: {err}"));
    }
}

/// The value of the first `"<key>": "<value>"` line of a JSON file written
/// one member to a line.
fn string_of<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let start = format!("\"{key}\": \"");
    json.lines().find_map(|line| line.trim_start().strip_prefix(&start)?.split('"').next())
}

/// The value of the top-level `"version"` line of package.json.
fn version_of(package_json: &str) -> Option<&str> {
    let line = package_json.lines().find(|line| line.starts_with("  \"version\":"))?;
    line.split('"').nth(3)
}
