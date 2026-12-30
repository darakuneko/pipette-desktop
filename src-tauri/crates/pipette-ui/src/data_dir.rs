// SPDX-License-Identifier: GPL-2.0-or-later
//! Where the program keeps its data while it is being built: a directory the
//! caller names, so that it cannot touch the installed app's data.

use std::ffi::OsString;
use std::path::PathBuf;

/// The environment variable naming the data directory.
pub const USER_DATA_DIR_VAR: &str = "PIPETTE_USER_DATA_DIR";

/// The directory `value` names; an unset or empty one is refused.
pub fn require_user_data_dir(value: Option<OsString>) -> Result<PathBuf, String> {
    value.filter(|value| !value.is_empty()).map(PathBuf::from).ok_or_else(|| {
        format!(
            "{USER_DATA_DIR_VAR} is not set. This build does not use the installed app's data; \
             set it to a directory of its own."
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_named_directory_is_accepted() {
        assert!(require_user_data_dir(None).is_err());
        assert!(require_user_data_dir(Some(OsString::new())).is_err());
        assert_eq!(require_user_data_dir(Some("/tmp/x".into())), Ok(PathBuf::from("/tmp/x")));
    }
}
