// SPDX-License-Identifier: GPL-2.0-or-later
//! The step around the install: what is recorded and what the program does
//! next.

#![allow(clippy::unwrap_used)] // A test fails on a broken setup.

use std::io;

use url::Url;

use super::*;
use crate::error::UpdateErrorCode;
use crate::failure::take_failure;

fn setup(fake_install: Option<PathBuf>) -> Setup {
    let manifest = Url::parse("http://127.0.0.1:1/manifest.json").unwrap();
    Setup { manifest, pubkey: String::new(), fake_install }
}

fn update() -> Verified {
    Verified::for_tests("0.5.0-beta.3", b"twelve bytes")
}

#[test]
fn an_install_answers_what_the_system_says() {
    for after in [
        AfterInstall::Exit,
        AfterInstall::Relaunch(Relaunch { program: "/x".into(), args: vec!["-a".into()] }),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let answer = after.clone();
        assert_eq!(record(&setup(None), &update(), dir.path(), |_| Ok(answer)), after);
        assert_eq!(take_failure(dir.path()), None);
    }
}

#[test]
fn a_failed_install_is_written_for_the_next_start_and_ends_the_program() {
    let dir = tempfile::tempdir().unwrap();
    let denied = |_: &Verified| Err(UpdateError::Io(io::ErrorKind::PermissionDenied.into()));
    assert_eq!(record(&setup(None), &update(), dir.path(), denied), AfterInstall::Exit);
    assert_eq!(
        take_failure(dir.path()),
        Some(UpdateFailure {
            version: "0.5.0-beta.3".into(),
            code: UpdateErrorCode::Permission,
            release_url: release_page_url("0.5.0-beta.3"),
            backup_path: None,
        })
    );
    let lost = |_: &Verified| Err(UpdateError::PreviousAppNotRestored("/home/u/Pipette.app".into()));
    assert_eq!(record(&setup(None), &update(), dir.path(), lost), AfterInstall::Exit);
    let failure = take_failure(dir.path()).unwrap();
    assert_eq!(failure.code, UpdateErrorCode::PreviousAppNotRestored);
    assert_eq!(failure.backup_path.as_deref(), Some("/home/u/Pipette.app"));
}

#[test]
fn a_fake_install_records_the_version_and_size_and_installs_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("installed.json");
    let never = |_: &Verified| -> Result<AfterInstall, UpdateError> { panic!("installed") };
    assert_eq!(record(&setup(Some(file.clone())), &update(), dir.path(), never), AfterInstall::Exit);
    let written: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(written, serde_json::json!({ "size": 12, "version": "0.5.0-beta.3" }));
    // A record that cannot be written is a failure of the install.
    let unwritable = setup(Some(dir.path().join("missing/dir/x.json")));
    assert_eq!(record(&unwritable, &update(), dir.path(), never), AfterInstall::Exit);
    assert!(take_failure(dir.path()).is_some());
}

#[cfg(target_os = "linux")]
#[test]
fn the_program_started_again_holds_none_of_this_one_s_descriptors() {
    use std::os::fd::AsRawFd as _;

    let dir = tempfile::tempdir().unwrap();
    // Open to children, as the AppImage runtime's pipe is.
    let held = dir.path().join("held");
    let file = std::fs::File::create(&held).unwrap();
    rustix::io::fcntl_setfd(&file, rustix::io::FdFlags::empty()).unwrap();
    assert!(file.as_raw_fd() > 2);
    let list = dir.path().join("descriptors");
    let script = r#"exec > "$1"; for fd in /proc/$$/fd/*; do readlink "$fd"; done; true"#;
    let args = ["-c".into(), script.into(), "sh".into(), list.clone().into()].to_vec();
    let relaunch = Relaunch { program: "/bin/sh".into(), args };
    assert!(relaunch.command().unwrap().status().unwrap().success());
    let listed = std::fs::read_to_string(list).unwrap();
    assert!(!listed.contains(held.to_str().unwrap()), "{listed}");
}

#[cfg(target_os = "linux")]
#[test]
fn the_program_started_again_does_not_work_inside_the_old_mount() {
    let mut command = Command::new("/bin/true");
    leave_behind(&mut command, Some(std::env::current_dir().unwrap())).unwrap();
    assert_eq!(command.get_current_dir(), Some(Path::new("/")));
    let mut command = Command::new("/bin/true");
    let elsewhere = tempfile::tempdir().unwrap();
    leave_behind(&mut command, Some(elsewhere.path().to_owned())).unwrap();
    assert_eq!(command.get_current_dir(), None);
}

#[test]
fn a_folder_that_takes_and_renames_a_file_can_be_replaced_in() {
    let dir = tempfile::tempdir().unwrap();
    try_a_file(dir.path()).unwrap();
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_written_is_refused() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("apps");
    std::fs::create_dir(&folder).unwrap();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o555)).unwrap();
    // Root writes anyway: then there is nothing to check.
    if std::fs::write(folder.join("probe"), b"").is_err() {
        let err = UpdateError::from(try_a_file(&folder).unwrap_err());
        assert_eq!(err.code(), UpdateErrorCode::Permission);
    }
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn a_read_only_file_system_is_told_as_one_that_cannot_be_written() {
    let err = UpdateError::Io(io::ErrorKind::ReadOnlyFilesystem.into());
    assert_eq!(err.code(), UpdateErrorCode::Permission);
}
