// SPDX-License-Identifier: GPL-2.0-or-later
//! Where the program keeps its data, by the rule of `pipette_fs`, which the
//! Tauri app follows too: the directory `PIPETTE_USER_DATA_DIR` names; else,
//! for a distributed build, the shipped app's; else a directory of its own, so
//! that a build of one's own never opens the shipped app's data.

use std::ffi::OsString;
use std::path::PathBuf;

pub use pipette_fs::USER_DATA_DIR_ENV as USER_DATA_DIR_VAR;
use pipette_fs::UserDataError;

/// Whether this process is a distributed build: a release build without the
/// development tools, run from the executable a release ships. A program in
/// Cargo's target directory is not one, whatever it was built as.
pub fn distributed_build() -> bool {
    pipette_fs::is_distributed_build(cfg!(release_profile) && !cfg!(feature = "dev-tools"))
}

/// The program's data directory. It is not created.
pub fn user_data_dir() -> Result<PathBuf, UserDataError> {
    pipette_fs::user_data_dir(distributed_build())
}

/// The directory `value`, the content of `PIPETTE_USER_DATA_DIR`, names; an
/// unset or empty one is refused. For the examples and tools, which have no
/// directory of their own.
pub fn require_user_data_dir(value: Option<OsString>) -> Result<PathBuf, String> {
    pipette_fs::user_data_override(value).map(PathBuf::from).ok_or_else(|| {
        format!("{USER_DATA_DIR_VAR} is not set. This tool has no data directory of its own; name one.")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_takes_only_a_named_directory() {
        assert!(require_user_data_dir(None).is_err());
        assert!(require_user_data_dir(Some(OsString::new())).is_err());
        assert_eq!(require_user_data_dir(Some("/tmp/x".into())), Ok(PathBuf::from("/tmp/x")));
    }

    #[test]
    fn a_program_in_the_target_directory_is_not_a_distributed_build() {
        // This test program is in Cargo's target directory: it is not one as
        // it is built, and would not be one as a release build either.
        assert!(!distributed_build());
        assert!(!pipette_fs::is_distributed_build(true));
    }
}
