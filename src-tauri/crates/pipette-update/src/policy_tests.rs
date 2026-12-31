// SPDX-License-Identifier: GPL-2.0-or-later
//! The cases of the Tauri app's update policy.

#![allow(clippy::unwrap_used)] // A test fails on a broken setup.

use super::*;

fn version(text: &str) -> Version {
    Version::parse(text).unwrap()
}

#[test]
fn a_pre_release_reads_the_beta_manifest_and_a_release_the_stable_one() {
    assert_eq!(channel_for(&version("0.5.0-beta.2")), Channel::Beta);
    assert_eq!(channel_for(&version("0.5.0-rc.1")), Channel::Beta);
    assert_eq!(channel_for(&version("0.5.0")), Channel::Stable);
    // Build metadata is not a pre-release part.
    assert_eq!(channel_for(&version("0.5.0+build.7")), Channel::Stable);
    assert_eq!(
        manifest_url(Channel::Beta),
        "https://github.com/darakuneko/pipette-desktop/releases/download/updater-manifest/beta.json"
    );
    assert_eq!(
        manifest_url(Channel::Stable),
        "https://github.com/darakuneko/pipette-desktop/releases/download/updater-manifest/stable.json"
    );
}

#[test]
fn the_release_page_is_the_tag_of_the_version() {
    let page = "https://github.com/darakuneko/pipette-desktop/releases/tag/v0.5.0-beta.2";
    assert_eq!(release_page_url("0.5.0-beta.2"), page);
    assert_eq!(release_page_url("v0.5.0-beta.2"), page);
}

#[test]
fn only_the_exact_skipped_version_is_not_offered() {
    assert!(should_offer("0.5.0-beta.3", None));
    assert!(!should_offer("0.5.0-beta.3", Some("0.5.0-beta.3")));
    assert!(!should_offer("v0.5.0-beta.3", Some("0.5.0-beta.3")));
    assert!(!should_offer("0.5.0-beta.3", Some("v0.5.0-beta.3")));
    // A newer version than the skipped one, and an older one.
    assert!(should_offer("0.5.0-beta.4", Some("0.5.0-beta.3")));
    assert!(should_offer("0.5.0", Some("0.5.0-beta.3")));
    assert!(should_offer("0.5.0-beta.2", Some("0.5.0-beta.3")));
    // Not a semver comparison: a different spelling is another version.
    assert!(should_offer("0.5.0-beta.3", Some("0.5.0-beta.03")));
}

#[test]
fn a_release_build_accepts_only_an_override_under_the_release_downloads() {
    let staging =
        "https://github.com/darakuneko/pipette-desktop/releases/download/updater-manifest/staging.json";
    assert_eq!(manifest_override(Some(staging), false).unwrap().unwrap().as_str(), staging);
    assert_eq!(manifest_override(None, false), Ok(None));
    assert_eq!(manifest_override(Some("  "), false), Ok(None));
    for refused in [
        "http://github.com/darakuneko/pipette-desktop/releases/download/updater-manifest/staging.json",
        "https://github.com/darakuneko/pipette-desktop/releases/download/../../other/releases/download/x.json",
        "https://github.com/darakuneko/pipette-desktop/releases/download/%2e%2e/%2e%2e/x/beta.json",
        "https://github.com/darakuneko/pipette-desktop-fork/releases/download/updater-manifest/beta.json",
        "https://github.com:8443/darakuneko/pipette-desktop/releases/download/updater-manifest/beta.json",
        "https://user@github.com/darakuneko/pipette-desktop/releases/download/updater-manifest/beta.json",
        "https://github.com.evil.example/darakuneko/pipette-desktop/releases/download/x.json",
        "https://github.com/darakuneko/pipette-desktop/releases/download/updater-manifest/beta.json?x=1",
        "https://github.com/darakuneko/pipette-desktop/releases/download/updater-manifest/beta.json#x",
        "http://127.0.0.1:8080/beta.json",
        "not a url",
    ] {
        assert!(manifest_override(Some(refused), false).is_err(), "{refused}");
    }
}

#[test]
fn a_build_with_the_tools_also_accepts_the_loopback_interface() {
    for accepted in ["http://127.0.0.1:8080/beta.json", "https://[::1]:9/beta.json"] {
        assert!(manifest_override(Some(accepted), true).unwrap().is_some(), "{accepted}");
    }
    for refused in [
        "http://localhost:8080/beta.json",
        "http://10.0.0.1/beta.json",
        "http://u:p@127.0.0.1:8080/beta.json",
        "file:///tmp/beta.json",
    ] {
        assert!(manifest_override(Some(refused), true).is_err(), "{refused}");
    }
}

#[test]
fn a_disk_image_and_app_translocation_block_a_macos_update() {
    assert!(macos_app_location_blocked(Path::new("/Volumes/Pipette/Pipette.app/Contents/MacOS/pipette")));
    assert!(macos_app_location_blocked(Path::new(
        "/private/var/folders/x/AppTranslocation/ABC/d/Pipette.app/Contents/MacOS/pipette"
    )));
    assert!(!macos_app_location_blocked(Path::new("/Applications/Pipette.app/Contents/MacOS/pipette")));
    assert!(!macos_app_location_blocked(Path::new(
        "/Users/u/Applications/Volumes.app/Contents/MacOS/pipette"
    )));
}

/// The conditions of an installed release on `platform`.
struct Case {
    dev_tools: bool,
    distributed: bool,
    e2e_mark: bool,
    platform: Platform,
    exe: PathBuf,
    appimage_run: bool,
    manifest_override: Option<Url>,
    version: Version,
}

impl Case {
    fn release(platform: Platform) -> Self {
        Self {
            dev_tools: false,
            distributed: true,
            e2e_mark: false,
            platform,
            exe: PathBuf::from("/Applications/Pipette.app/Contents/MacOS/pipette"),
            appimage_run: true,
            manifest_override: None,
            version: version("0.5.0-beta.2"),
        }
    }

    fn enabled(&self) -> Result<Url, &'static str> {
        updater_enabled(&Conditions {
            dev_tools: self.dev_tools,
            distributed: self.distributed,
            e2e_mark: self.e2e_mark,
            platform: self.platform,
            exe: &self.exe,
            appimage_run: self.appimage_run,
            manifest_override: self.manifest_override.as_ref(),
            version: &self.version,
        })
    }
}

#[test]
fn an_installed_release_reads_the_manifest_of_its_channel() {
    for platform in [Platform::Linux, Platform::MacOs, Platform::Windows] {
        assert_eq!(Case::release(platform).enabled().unwrap().to_string(), manifest_url(Channel::Beta));
    }
    let mut stable = Case::release(Platform::Windows);
    stable.version = version("0.5.0");
    assert_eq!(stable.enabled().unwrap().to_string(), manifest_url(Channel::Stable));
    let mut staging = Case::release(Platform::Linux);
    let address = format!("{RELEASE_DOWNLOAD_PREFIX}{MANIFEST_TAG}/staging.json");
    let url = manifest_override(Some(&address), false).unwrap().unwrap();
    staging.manifest_override = Some(url.clone());
    assert_eq!(staging.enabled().unwrap(), url);
}

#[test]
fn only_a_replaceable_distributed_release_outside_an_e2e_run_updates() {
    let mut built = Case::release(Platform::Windows);
    built.distributed = false;
    assert!(built.enabled().is_err());
    let mut e2e = Case::release(Platform::Windows);
    e2e.e2e_mark = true;
    assert!(e2e.enabled().is_err());
    let mut extracted = Case::release(Platform::Linux);
    extracted.appimage_run = false;
    assert!(extracted.enabled().is_err());
    let mut dmg = Case::release(Platform::MacOs);
    dmg.exe = PathBuf::from("/Volumes/Pipette/Pipette.app/Contents/MacOS/pipette");
    assert!(dmg.enabled().is_err());
    assert!(Case::release(Platform::Other).enabled().is_err());
}

#[test]
fn a_build_with_the_tools_updates_only_from_the_loopback_interface() {
    let mut tools = Case::release(Platform::Linux);
    tools.dev_tools = true;
    tools.distributed = false;
    tools.e2e_mark = true;
    assert!(tools.enabled().is_err());
    tools.manifest_override = manifest_override(Some(&manifest_url(Channel::Beta)), true).unwrap();
    assert!(tools.enabled().is_err());
    let fake = manifest_override(Some("http://127.0.0.1:4/beta.json"), true).unwrap().unwrap();
    tools.manifest_override = Some(fake.clone());
    assert_eq!(tools.enabled().unwrap(), fake);
}

#[test]
fn this_test_program_does_not_update_itself() {
    // Not distributed, and no override in the environment of the tests.
    let version = version("0.7.0");
    let running = Running { version: &version, distributed: false, e2e_mark: false };
    assert!(Setup::resolve(&running).is_err());
}
