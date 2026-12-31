// SPDX-License-Identifier: GPL-2.0-or-later
//! The decisions of the in-app update that need no app: which manifest a
//! version reads, the release page of a version, whether a version the user
//! skipped is offered, which manifest address an override may name, and
//! whether this process updates itself at all.

use std::path::{Path, PathBuf};

use pipette_fs::Platform;
use semver::Version;
use url::Url;

/// The repository the releases are published in.
pub const REPOSITORY_URL: &str = "https://github.com/darakuneko/pipette-desktop";

/// Where every asset of a release is downloaded from; the manifests live in
/// the fixed pre-release `updater-manifest` under it.
pub const RELEASE_DOWNLOAD_PREFIX: &str = "https://github.com/darakuneko/pipette-desktop/releases/download/";

/// The tag of the pre-release that holds the channel manifests.
pub const MANIFEST_TAG: &str = "updater-manifest";

/// The key the releases are signed with: the updater's `pubkey` in the Tauri
/// app's tauri.conf.json, which tests/release_key.rs compares.
pub const RELEASE_PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEVGNDVEOTNGN0ZFRDYzOTEKUldTUlkrMS9QOWxGNzM4WElhcmRjRFByUXFHdzJhTjlpdHNXQ0FFdDVtN3V4YlFPUWliUzdpSjEK";

/// A staging manifest.
pub const MANIFEST_URL_ENV: &str = "PIPETTE_UPDATER_MANIFEST_URL";

/// Builds with the development tools: the public key the tests sign with.
#[cfg(feature = "dev-tools")]
const DEV_PUBKEY_ENV: &str = "PIPETTE_DEV_UPDATER_PUBKEY";

/// Builds with the development tools: the file a fake install writes.
#[cfg(feature = "dev-tools")]
const DEV_FAKE_INSTALL_ENV: &str = "PIPETTE_DEV_UPDATER_FAKE_INSTALL";

/// The manifest a version reads. A version with a pre-release part
/// (0.5.0-beta.2) reads the beta manifest, which also lists the stable
/// releases; one without reads the stable manifest only. The channel
/// follows the running version, so updating from a beta to a stable
/// release moves the app to the stable channel for good.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Stable,
    Beta,
}

impl Channel {
    pub fn name(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Beta => "beta",
        }
    }
}

pub fn channel_for(version: &Version) -> Channel {
    if version.pre.is_empty() { Channel::Stable } else { Channel::Beta }
}

/// The manifest of `channel`: `<channel>.json` of the `updater-manifest`
/// pre-release.
pub fn manifest_url(channel: Channel) -> String {
    format!("{RELEASE_DOWNLOAD_PREFIX}{MANIFEST_TAG}/{}.json", channel.name())
}

/// `version` without one leading `v`.
fn strip_v(version: &str) -> &str {
    version.strip_prefix('v').unwrap_or(version)
}

/// The release page of `version` (its tag `v<version>`).
pub fn release_page_url(version: &str) -> String {
    format!("{REPOSITORY_URL}/releases/tag/v{}", strip_v(version))
}

/// Whether the update to `version` is offered at startup: not when it is
/// exactly the version the user skipped (both without a leading `v`). A
/// newer version than the skipped one is offered again.
pub fn should_offer(version: &str, skipped: Option<&str>) -> bool {
    skipped.is_none_or(|skipped| strip_v(skipped) != strip_v(version))
}

/// Whether `url` is http(s) on 127.0.0.1 or [::1], the addresses of the
/// fake update server of the tests.
pub(crate) fn is_loopback(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && matches!(url.host_str(), Some("127.0.0.1" | "[::1]"))
        && url.username().is_empty()
        && url.password().is_none()
}

/// Whether `url`, as parsed (dot segments resolved), lies under the
/// release downloads of the repository, with no user, port, query or
/// fragment.
fn is_release_download(url: &Url) -> bool {
    url.as_str().starts_with(RELEASE_DOWNLOAD_PREFIX)
        && url.port().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
}

/// The manifest address the override variable names (`value`), `None` when
/// it is unset or empty. Every build accepts an https address under the
/// repository's release downloads (a staging manifest); a build with the
/// development tools also accepts one on the loopback interface.
fn manifest_override(value: Option<&str>, dev_tools: bool) -> Result<Option<Url>, String> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let url = Url::parse(value).map_err(|err| format!("{value:?} is not a URL: {err}"))?;
    if is_release_download(&url) || (dev_tools && is_loopback(&url)) {
        Ok(Some(url))
    } else if dev_tools {
        Err(format!("{value:?} is neither under {RELEASE_DOWNLOAD_PREFIX} nor on the loopback interface"))
    } else {
        Err(format!("{value:?} is not under {RELEASE_DOWNLOAD_PREFIX}"))
    }
}

/// Whether a macOS app runs from where it cannot be replaced: a mounted
/// disk image (`/Volumes/`) or the read-only copy Gatekeeper's app
/// translocation runs a quarantined app from.
fn macos_app_location_blocked(exe: &Path) -> bool {
    exe.starts_with("/Volumes") || exe.components().any(|part| part.as_os_str() == "AppTranslocation")
}

/// What decides whether this process updates itself.
struct Conditions<'a> {
    dev_tools: bool,
    distributed: bool,
    e2e_mark: bool,
    platform: Platform,
    exe: &'a Path,
    appimage_run: bool,
    manifest_override: Option<&'a Url>,
    version: &'a Version,
}

/// Whether this process updates itself, and from which manifest; the reason
/// when it does not.
///
/// A build with the development tools updates only from a manifest on the
/// loopback interface (the fake update server). Any other build updates
/// when it is a distributed build outside an e2e run, run from where it can
/// be replaced: an AppImage the runtime started on Linux, an app outside a
/// disk image and app translocation on macOS, the installed app on Windows.
fn updater_enabled(conditions: &Conditions<'_>) -> Result<Url, &'static str> {
    if conditions.dev_tools {
        return match conditions.manifest_override {
            Some(url) if is_loopback(url) => Ok(url.clone()),
            _ => Err(
                "a build with the development tools updates only from a manifest on the loopback interface",
            ),
        };
    }
    if !conditions.distributed {
        return Err("not a distributed build");
    }
    if conditions.e2e_mark {
        return Err("an e2e run");
    }
    match conditions.platform {
        Platform::Linux if !conditions.appimage_run => return Err("not run as an AppImage"),
        Platform::MacOs if macos_app_location_blocked(conditions.exe) => {
            return Err("run from a disk image or a translocated copy");
        }
        Platform::Other => return Err("no release for this system"),
        Platform::Linux | Platform::MacOs | Platform::Windows => {}
    }
    match conditions.manifest_override {
        Some(url) => Ok(url.clone()),
        None => Url::parse(&manifest_url(channel_for(conditions.version)))
            .map_err(|_| "the manifest address does not parse"),
    }
}

/// What the app tells about itself.
pub struct Running<'a> {
    /// The running version.
    pub version: &'a Version,
    /// A release build without the development tools, run from the
    /// executable a release ships.
    pub distributed: bool,
    /// The run is marked as an e2e run.
    pub e2e_mark: bool,
}

/// How this process updates itself.
#[derive(Debug, Clone)]
pub struct Setup {
    pub manifest: Url,
    /// The key updates are verified with.
    pub pubkey: String,
    /// Where a fake install is recorded instead of installing (development
    /// tools).
    pub fake_install: Option<PathBuf>,
}

impl Setup {
    /// The setup of this process from what `running` says and the
    /// environment, or why it does not update itself.
    pub fn resolve(running: &Running<'_>) -> Result<Self, String> {
        let dev_tools = cfg!(feature = "dev-tools");
        let manifest_override = manifest_override(std::env::var(MANIFEST_URL_ENV).ok().as_deref(), dev_tools)
            .map_err(|err| format!("{MANIFEST_URL_ENV} ignored: {err}"))?;
        let exe = std::env::current_exe().unwrap_or_default();
        let manifest = updater_enabled(&Conditions {
            dev_tools,
            distributed: running.distributed,
            e2e_mark: running.e2e_mark,
            platform: Platform::current(),
            exe: &exe,
            appimage_run: pipette_fs::is_appimage_run(),
            manifest_override: manifest_override.as_ref(),
            version: running.version,
        })?;
        let (pubkey, fake_install) = overrides();
        Ok(Self { manifest, pubkey, fake_install })
    }
}

/// The key and the fake install of a build with the development tools.
#[cfg(feature = "dev-tools")]
fn overrides() -> (String, Option<PathBuf>) {
    let pubkey = std::env::var(DEV_PUBKEY_ENV).ok().filter(|key| !key.trim().is_empty());
    let fake_install = std::env::var_os(DEV_FAKE_INSTALL_ENV).filter(|path| !path.is_empty());
    (pubkey.unwrap_or_else(|| RELEASE_PUBKEY.to_owned()), fake_install.map(PathBuf::from))
}

#[cfg(not(feature = "dev-tools"))]
fn overrides() -> (String, Option<PathBuf>) {
    (RELEASE_PUBKEY.to_owned(), None)
}

#[cfg(test)]
#[path = "policy_tests.rs"]
mod tests;
