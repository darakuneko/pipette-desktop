// SPDX-License-Identifier: GPL-2.0-or-later
//! The update manifest: the version and, for each system and package, the
//! file and its signature (`latest.json` of a release, and the channel
//! manifests).

use std::collections::HashMap;

use semver::Version;
use serde::Deserialize;
use url::Url;

use crate::error::UpdateError;

/// The system, processor and package of a build, as the manifest names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) os: &'static str,
    pub(crate) arch: &'static str,
    pub(crate) installer: &'static str,
}

impl Target {
    /// This build's, `None` where no release exists.
    pub(crate) fn current() -> Option<Self> {
        let (os, installer) = if cfg!(target_os = "linux") {
            ("linux", "appimage")
        } else if cfg!(target_os = "macos") {
            ("darwin", "app")
        } else if cfg!(target_os = "windows") {
            ("windows", "nsis")
        } else {
            return None;
        };
        let arch = if cfg!(target_arch = "x86_64") {
            "x86_64"
        } else if cfg!(target_arch = "aarch64") {
            "aarch64"
        } else {
            return None;
        };
        Some(Self { os, arch, installer })
    }

    /// The manifest's names for this target, the package's own first.
    fn keys(self) -> [String; 2] {
        let Self { os, arch, installer } = self;
        [format!("{os}-{arch}-{installer}"), format!("{os}-{arch}")]
    }
}

#[derive(Debug, Clone, Deserialize)]
struct Entry {
    url: String,
    signature: String,
}

#[derive(Deserialize)]
struct Raw {
    version: String,
    platforms: HashMap<String, Entry>,
}

pub(crate) struct Manifest {
    pub(crate) version: Version,
    platforms: HashMap<String, Entry>,
}

impl Manifest {
    pub(crate) fn parse(body: &[u8]) -> Result<Self, UpdateError> {
        let raw: Raw = serde_json::from_slice(body).map_err(|err| UpdateError::Manifest(err.to_string()))?;
        let version = Version::parse(raw.version.trim_start_matches('v'))
            .map_err(|err| UpdateError::Manifest(format!("version {:?}: {err}", raw.version)))?;
        Ok(Self { version, platforms: raw.platforms })
    }

    /// The file of `target` and its signature.
    pub(crate) fn file_of(&self, target: Target) -> Result<(Url, String), UpdateError> {
        let keys = target.keys();
        let entry = keys
            .iter()
            .find_map(|key| self.platforms.get(key))
            .ok_or_else(|| UpdateError::NoTarget(keys.join(", ")))?;
        let url =
            Url::parse(&entry.url).map_err(|err| UpdateError::Manifest(format!("file address: {err}")))?;
        Ok((url, entry.signature.clone()))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // A test fails on a broken setup.

    use super::*;

    const LINUX: Target = Target { os: "linux", arch: "x86_64", installer: "appimage" };

    fn manifest(platforms: &str) -> Manifest {
        Manifest::parse(format!(r#"{{"version":"v0.7.0","notes":"n","platforms":{platforms}}}"#).as_bytes())
            .unwrap()
    }

    #[test]
    fn the_package_s_own_entry_comes_first() {
        let both = manifest(
            r#"{"linux-x86_64":{"url":"https://a/plain","signature":"p"},
                "linux-x86_64-appimage":{"url":"https://a/image","signature":"i"}}"#,
        );
        assert_eq!(both.version, Version::new(0, 7, 0));
        assert_eq!(both.file_of(LINUX).unwrap().0.as_str(), "https://a/image");
        let plain = manifest(r#"{"linux-x86_64":{"url":"https://a/plain","signature":"p"}}"#);
        assert_eq!(plain.file_of(LINUX).unwrap().1, "p");
    }

    #[test]
    fn a_manifest_without_this_system_is_an_error() {
        let other = manifest(r#"{"windows-x86_64":{"url":"https://a/exe","signature":"s"}}"#);
        assert!(matches!(other.file_of(LINUX), Err(UpdateError::NoTarget(_))));
    }

    #[test]
    fn what_is_not_a_manifest_is_refused() {
        for body in ["<html>", "{}", r#"{"version":"soon","platforms":{}}"#, r#"{"version":"1.0.0"}"#] {
            assert!(matches!(Manifest::parse(body.as_bytes()), Err(UpdateError::Manifest(_))), "{body}");
        }
    }
}
