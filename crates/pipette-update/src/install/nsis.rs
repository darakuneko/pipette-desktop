// SPDX-License-Identifier: GPL-2.0-or-later
//! Starting the NSIS installer (pipette-ui/packaging/windows/installer.nsi):
//! passive (a progress window only), as an update (no new shortcuts), starting
//! the program again with the same arguments when done.

use std::ffi::OsString;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

/// One argument of the program to start again, quoted for the installer,
/// which would read a `/` as the start of an option of its own.
fn quoted(arg: &str) -> String {
    let quote = arg.is_empty() || arg.contains([' ', '\t', '/']);
    let mut out = String::new();
    let mut backslashes = 0;
    if quote {
        out.push('"');
    }
    for c in arg.chars() {
        if c == '\\' {
            backslashes += 1;
        } else {
            if c == '"' {
                // One more than the backslashes before it: 2n + 1 in all.
                out.extend(std::iter::repeat_n('\\', backslashes + 1));
            }
            backslashes = 0;
        }
        out.push(c);
    }
    if quote {
        // Doubled before the closing quote.
        out.extend(std::iter::repeat_n('\\', backslashes));
        out.push('"');
    }
    out
}

/// The installer's command line for starting the program again with `args`.
pub(super) fn parameters(args: &[OsString]) -> String {
    let mut parameters = "/P /UPDATE /R /ARGS".to_owned();
    for arg in args {
        parameters.push(' ');
        parameters.push_str(&quoted(&arg.to_string_lossy()));
    }
    parameters
}

/// Writes the installer into a new directory under `temp`, which stays: the
/// installer runs from it after this program has ended.
pub(super) fn write_installer(temp: &Path, version: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    if !bytes.starts_with(b"MZ") {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "the update is not a Windows program"));
    }
    let directory = tempfile::Builder::new().prefix("pipette-updater-").tempdir_in(temp)?.keep();
    let path = directory.join(format!("Pipette-{version}-installer.exe"));
    std::fs::File::create_new(&path)?.write_all(bytes)?;
    Ok(path)
}

#[cfg(target_os = "windows")]
pub(super) fn install_over_running(
    update: &crate::updater::Verified,
) -> Result<super::AfterInstall, crate::error::UpdateError> {
    use std::os::windows::process::CommandExt as _;

    let installer = write_installer(&std::env::temp_dir(), update.version(), update.bytes())?;
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    // As one string: the installer parses it by its own rules.
    std::process::Command::new(installer).raw_arg(parameters(&args)).spawn()?;
    Ok(super::AfterInstall::Exit)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // A test fails on a broken setup.

    use super::*;

    #[test]
    fn the_installer_is_told_to_update_quietly_and_start_again() {
        assert_eq!(parameters(&[]), "/P /UPDATE /R /ARGS");
        let args: Vec<OsString> = ["--hidden", "a b", "/x", "", r#"say "hi""#, r"C:\dir\", r"C:\a dir\"]
            .into_iter()
            .map(OsString::from)
            .collect();
        assert_eq!(
            parameters(&args),
            r#"/P /UPDATE /R /ARGS --hidden "a b" "/x" "" "say \"hi\"" C:\dir\ "C:\a dir\\""#
        );
        // A quote after backslashes, in an argument that needs no quoting.
        assert_eq!(quoted(r#"a\"b"#), r#"a\\\"b"#);
    }

    #[test]
    fn the_installer_is_written_where_it_stays() {
        let temp = tempfile::tempdir().unwrap();
        let path = write_installer(temp.path(), "0.7.0", b"MZ rest").unwrap();
        assert_eq!(path.file_name().unwrap(), "Pipette-0.7.0-installer.exe");
        assert!(path.starts_with(temp.path()));
        assert_eq!(std::fs::read(&path).unwrap(), b"MZ rest");
        let refused = write_installer(temp.path(), "0.7.0", b"not a program").unwrap_err();
        assert_eq!(refused.kind(), io::ErrorKind::InvalidData);
        assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 1);
    }
}
