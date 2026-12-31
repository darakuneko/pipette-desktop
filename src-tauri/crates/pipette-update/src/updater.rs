// SPDX-License-Identifier: GPL-2.0-or-later
//! Reading the manifest and fetching the update. Only a file whose signature
//! verified comes out as a [`Verified`], which is all that can be installed.

use std::time::Duration;

use pipette_net::{HttpClient as _, HttpResponse, Limits, Progress, ReqwestClient};
use semver::Version;
use url::Url;

use crate::error::UpdateError;
use crate::manifest::{Manifest, Target};
use crate::policy::{Setup, is_loopback};
use crate::signature;

/// The manifest: a small file, given up on after 30 seconds.
const MANIFEST_LIMITS: Limits = Limits {
    connect_timeout: Duration::from_secs(30),
    read_timeout: Duration::from_secs(30),
    total_timeout: Duration::from_secs(30),
    max_body_bytes: 1024 * 1024,
};

/// The update itself: the size limit is far above any package of the app.
const DOWNLOAD_LIMITS: Limits = Limits {
    connect_timeout: Duration::from_secs(30),
    read_timeout: Duration::from_secs(60),
    total_timeout: Duration::from_secs(30 * 60),
    max_body_bytes: 512 * 1024 * 1024,
};

/// A newer version the manifest offers for this system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    pub version: String,
    pub current_version: String,
    url: Url,
    signature: String,
}

/// An update downloaded whole, with a signature that verifies for its
/// version.
pub struct Verified {
    version: String,
    bytes: Vec<u8>,
}

impl Verified {
    #[cfg(test)]
    pub(crate) fn for_tests(version: &str, bytes: &[u8]) -> Self {
        Self { version: version.to_owned(), bytes: bytes.to_vec() }
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

impl std::fmt::Debug for Verified {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Verified({}, {} bytes)", self.version, self.bytes.len())
    }
}

pub struct Updater {
    manifest: Url,
    pubkey: String,
    current: Version,
    manifest_client: ReqwestClient,
    download_client: ReqwestClient,
}

impl Updater {
    /// The updater of `setup` for the running version `current`. With a
    /// manifest on the loopback interface (the tests'), nothing it requests
    /// can leave the machine.
    pub fn new(setup: &Setup, current: Version, user_agent: &str) -> Self {
        let client = |limits| {
            if is_loopback(&setup.manifest) {
                ReqwestClient::loopback_only(limits, user_agent)
            } else {
                ReqwestClient::new(limits, user_agent)
            }
        };
        Self {
            manifest: setup.manifest.clone(),
            pubkey: setup.pubkey.clone(),
            current,
            manifest_client: client(MANIFEST_LIMITS),
            download_client: client(DOWNLOAD_LIMITS),
        }
    }

    /// The update the manifest offers, `None` when there is nothing newer.
    /// Run on a Tokio runtime.
    pub async fn check(&self) -> Result<Option<Update>, UpdateError> {
        let response = self.manifest_client.get_bytes(self.manifest.as_str()).await?;
        let body = body_of(response)?;
        // 204: the server says this version is current.
        let Some(body) = body else { return Ok(None) };
        let manifest = Manifest::parse(&body)?;
        if manifest.version <= self.current {
            return Ok(None);
        }
        let target = Target::current().ok_or_else(|| UpdateError::NoTarget("unknown system".to_owned()))?;
        let (url, signature) = manifest.file_of(target)?;
        Ok(Some(Update {
            version: manifest.version.to_string(),
            current_version: self.current.to_string(),
            url,
            signature,
        }))
    }

    /// Downloads `update` and checks its signature, telling `progress` how
    /// much has come.
    pub async fn download(&self, update: &Update, progress: Progress<'_>) -> Result<Verified, UpdateError> {
        let response = self.download_client.get_bytes_with_progress(update.url.as_str(), progress).await?;
        let bytes = body_of(response)?.ok_or(UpdateError::Status(204))?;
        signature::verify(&bytes, &update.signature, &self.pubkey, &update.version)?;
        Ok(Verified { version: update.version.clone(), bytes })
    }
}

/// The body of a successful response, `None` for 204.
fn body_of(response: HttpResponse) -> Result<Option<Vec<u8>>, UpdateError> {
    match response.status {
        204 => Ok(None),
        _ if response.ok() => Ok(Some(response.body)),
        status => Err(UpdateError::Status(status)),
    }
}
