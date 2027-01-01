// SPDX-License-Identifier: GPL-2.0-or-later
//! Why an update step failed, and the short form of it the screens put in
//! words.

use std::io;
use std::path::PathBuf;

use pipette_net::HttpError;
use serde::{Deserialize, Serialize};

use crate::signature::SignatureError;

/// Why an update step failed. The failure file holds these names, and 0.5.x
/// and 0.6.x read and write it too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UpdateErrorCode {
    /// The manifest or the update could not be fetched or read.
    Network,
    /// The signature does not verify, or does not carry the announced version.
    Signature,
    /// The app's location cannot be written, a refused administrator prompt
    /// of macOS included.
    Permission,
    /// The app started quitting before the update was applied.
    Cancelled,
    /// Another check or the update is running.
    Busy,
    /// The install failed and the previous app could not be put back; it
    /// was kept elsewhere.
    PreviousAppNotRestored,
    Unknown,
}

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error(transparent)]
    Request(#[from] HttpError),
    #[error("the server answered {0}")]
    Status(u16),
    #[error("the update manifest cannot be read: {0}")]
    Manifest(String),
    #[error("the manifest has no update for this system ({0})")]
    NoTarget(String),
    #[error("the update is refused: {0}")]
    Signature(#[from] SignatureError),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("the previous app could not be put back; it is kept at {}", .0.display())]
    PreviousAppNotRestored(PathBuf),
    #[error("this program cannot be replaced: {0}")]
    NotReplaceable(&'static str),
}

impl UpdateError {
    pub fn code(&self) -> UpdateErrorCode {
        match self {
            Self::Request(_) | Self::Status(_) | Self::Manifest(_) | Self::NoTarget(_) => {
                UpdateErrorCode::Network
            }
            Self::Signature(_) => UpdateErrorCode::Signature,
            Self::Io(err)
                if matches!(
                    err.kind(),
                    io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem
                ) =>
            {
                UpdateErrorCode::Permission
            }
            Self::PreviousAppNotRestored(_) => UpdateErrorCode::PreviousAppNotRestored,
            Self::Io(_) | Self::NotReplaceable(_) => UpdateErrorCode::Unknown,
        }
    }
}
