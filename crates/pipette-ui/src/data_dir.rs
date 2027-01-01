// SPDX-License-Identifier: GPL-2.0-or-later
//! Where the program keeps its data, by the rule of `pipette_fs`: the
//! directory `PIPETTE_USER_DATA_DIR` names; else, for a distributed build,
//! the one version 0.4 kept its data in; else a directory of its own, so that
//! a build of one's own never opens the installed app's data.

use std::path::PathBuf;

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
