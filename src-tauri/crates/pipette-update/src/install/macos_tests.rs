// SPDX-License-Identifier: GPL-2.0-or-later
//! The bundle replacement in temporary directories.

#![allow(clippy::unwrap_used)] // A test fails on a broken setup.

use flate2::Compression;
use flate2::write::GzEncoder;

use super::*;

/// A `.app.tar.gz` of the files `paths`, each holding its path.
fn archive(paths: &[&str]) -> Vec<u8> {
    let mut tar = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
    for path in paths {
        let mut header = tar::Header::new_gnu();
        header.set_size(path.len() as u64);
        header.set_mode(0o755);
        // Written into the header: the builder refuses a path with `..`.
        header.as_old_mut().name[..path.len()].copy_from_slice(path.as_bytes());
        header.set_cksum();
        tar.append(&header, path.as_bytes()).unwrap();
    }
    tar.into_inner().unwrap().finish().unwrap()
}

struct Installed {
    root: tempfile::TempDir,
    app: PathBuf,
    temp: PathBuf,
}

/// An installed bundle and a temporary directory of its own.
fn installed() -> Installed {
    let root = tempfile::tempdir().unwrap();
    let app = root.path().join("Applications/Pipette.app");
    std::fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
    std::fs::write(app.join("Contents/MacOS/pipette"), "old").unwrap();
    std::fs::write(app.join("Contents/old-only"), "old").unwrap();
    let temp = root.path().join("temp");
    std::fs::create_dir(&temp).unwrap();
    Installed { root, app, temp }
}

fn entries(dir: &Path) -> usize {
    std::fs::read_dir(dir).unwrap().count()
}

fn never(_: &str) -> io::Result<()> {
    panic!("an administrator was asked")
}

#[test]
fn the_bundle_of_a_program_is_told_by_its_path() {
    let exe = Path::new("/Applications/My Pipette.app/Contents/MacOS/pipette");
    assert_eq!(bundle_of(exe), Some(Path::new("/Applications/My Pipette.app")));
    for other in ["/usr/bin/pipette", "/a/Pipette.app/MacOS/pipette", "/a/Pipette/Contents/MacOS/pipette"] {
        assert_eq!(bundle_of(Path::new(other)), None, "{other}");
    }
}

#[test]
fn the_new_bundle_takes_the_place_of_the_old_one() {
    let Installed { root: _root, app, temp } = installed();
    let update = archive(&["Pipette.app/Contents/MacOS/pipette", "Pipette.app/Contents/Info.plist"]);
    replace(&app, &update, &temp, None, never).unwrap();
    assert_eq!(
        std::fs::read_to_string(app.join("Contents/MacOS/pipette")).unwrap(),
        "Pipette.app/Contents/MacOS/pipette"
    );
    assert!(app.join("Contents/Info.plist").exists());
    assert!(!app.join("Contents/old-only").exists());
    assert_eq!(std::fs::metadata(&app).unwrap().permissions().mode() & 0o777, 0o755);
    // Nothing is left behind.
    assert_eq!(entries(&temp), 0);
    assert_eq!(entries(app.parent().unwrap()), 1);
}

#[test]
fn an_archive_that_cannot_be_unpacked_leaves_the_app_alone() {
    let Installed { root, app, temp } = installed();
    for update in [b"not an archive".to_vec(), archive(&["Pipette.app/../../escaped"])] {
        assert!(replace(&app, &update, &temp, None, never).is_err());
        assert_eq!(std::fs::read_to_string(app.join("Contents/MacOS/pipette")).unwrap(), "old");
        assert_eq!(entries(&temp), 0);
        assert!(!root.path().join("escaped").exists());
    }
}

#[test]
fn a_directory_of_another_s_needs_an_administrator_and_a_refusal_changes_nothing() {
    let Installed { root: _root, app, temp } = installed();
    let applications = app.parent().unwrap().to_path_buf();
    std::fs::set_permissions(&applications, std::fs::Permissions::from_mode(0o555)).unwrap();
    // Root writes anyway: then there is nothing to check.
    if std::fs::write(applications.join("probe"), b"").is_err() {
        let mut asked = None;
        let refused = |command: &str| {
            asked = Some(command.to_owned());
            Err(io::Error::from(io::ErrorKind::PermissionDenied))
        };
        let err = replace(&app, &archive(&["Pipette.app/Contents/MacOS/pipette"]), &temp, None, refused)
            .unwrap_err();
        assert_eq!(err.code(), crate::UpdateErrorCode::Permission);
        assert!(asked.unwrap().contains(&app.to_string_lossy().into_owned()));
        assert_eq!(std::fs::read_to_string(app.join("Contents/MacOS/pipette")).unwrap(), "old");
        assert_eq!(entries(&temp), 0);
    }
    std::fs::set_permissions(&applications, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn a_failed_move_is_undone() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("Pipette.app");
    std::fs::create_dir(&app).unwrap();
    std::fs::write(app.join("mark"), "old").unwrap();
    let missing = dir.path().join("staged");
    assert!(move_in(&app, &missing, &dir.path().join("backup")).is_err());
    assert_eq!(std::fs::read_to_string(app.join("mark")).unwrap(), "old");
}

#[test]
fn a_previous_app_that_did_not_get_back_is_kept_beside_the_app_or_at_home() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("Pipette.app");
    let backup_of = |name: &str| {
        let backup_dir = tempfile::Builder::new().prefix(name).tempdir_in(dir.path()).unwrap();
        let backup = backup_dir.path().join("previous.app");
        std::fs::create_dir(&backup).unwrap();
        (backup_dir, backup)
    };
    let (backup_dir, backup) = backup_of("one");
    assert_eq!(
        keep_backup(&app, backup_dir, &backup, None),
        Some(dir.path().join("Pipette (previous version).app"))
    );
    // That name is taken now: home has it.
    let home = dir.path().join("home");
    std::fs::create_dir(&home).unwrap();
    std::fs::write(dir.path().join("Pipette (previous version).app/mark"), "kept").unwrap();
    let (backup_dir, backup) = backup_of("two");
    assert_eq!(
        keep_backup(&app, backup_dir, &backup, Some(&home)),
        Some(home.join("Pipette (previous version).app"))
    );
    // Nowhere to move it: it stays where it is.
    let (backup_dir, backup) = backup_of("three");
    std::fs::create_dir_all(home.join("Pipette (previous version).app")).unwrap();
    assert_eq!(keep_backup(&app, backup_dir, &backup, None), Some(backup.clone()));
    assert!(backup.exists());
    // With the app in place there is nothing to keep.
    std::fs::create_dir(&app).unwrap();
    let (backup_dir, backup) = backup_of("four");
    assert_eq!(keep_backup(&app, backup_dir, &backup, None), None);
}

#[test]
fn the_administrator_s_command_holds_any_path_as_one_word() {
    let command = privileged_command(
        Path::new("/Applications/It's $HOME.app"),
        Path::new("/tmp/staged"),
        Path::new("/tmp/backup"),
    );
    assert!(command.contains(r"'/Applications/It'\''s $HOME.app'"), "{command}");
    assert_eq!(applescript_string(r#"a "b" \c"#), r#""a \"b\" \\c""#);
}
