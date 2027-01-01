// SPDX-License-Identifier: GPL-2.0-or-later
//! The names the packages rest on (the program's, the application id and the
//! desktop entry's) and the licences each package carries.

#![allow(clippy::unwrap_used)]

use std::path::Path;

use pipette_ui::app::{APP_ID, APP_TITLE};
use pipette_ui::windows_resource::{COMPANY, COPYRIGHT};

const DESKTOP: &str = include_str!("../../packaging/linux/pipette-desktop.desktop");
const METAINFO: &str = include_str!("../../../../build/linux/app.pipette.desktop.metainfo.xml");
/// The script of the Windows installer.
const INSTALLER: &str = include_str!("../../packaging/windows/installer.nsi");
const PACKAGE_JSON: &str = include_str!("../../../../package.json");
const APPIMAGE: &str = include_str!("../../../../scripts/package-appimage.sh");
const MAC: &str = include_str!("../../../../scripts/package-macos.sh");
const PLIST: &str = include_str!("../../packaging/macos/Info.plist");
const RELEASE: &str = include_str!("../../../../.github/workflows/release.yml");
const CI: &str = include_str!("../../../../.github/workflows/ci.yml");
const LICENCE_TABLES: &str = include_str!("../../../../scripts/third-party-licenses/tables.ts");
/// The list of the third-party software, written into dist/.
const NOTICES: &str = "THIRD-PARTY-LICENSES.txt";

fn entry(key: &str) -> &str {
    let prefix = format!("{key}=");
    DESKTOP.lines().find_map(|line| line.strip_prefix(&prefix)).unwrap()
}

/// The value of `!define <name> "<value>"` in the Windows installer.
fn installer(name: &str) -> &str {
    let prefix = format!("!define {name} \"");
    INSTALLER.lines().find_map(|line| line.strip_prefix(&prefix)?.strip_suffix('"')).unwrap()
}

/// The program's file name without the extension.
fn program() -> &'static str {
    Path::new(env!("CARGO_BIN_EXE_pipette")).file_stem().unwrap().to_str().unwrap()
}

/// An update finds the installed program, its registry entries and its
/// shortcuts by these names, and notifications show under the shortcuts'
/// application id.
#[test]
fn the_windows_installer_goes_by_the_program_s_names() {
    assert_eq!(installer("MAINBINARYNAME"), program());
    assert_eq!(installer("BUNDLEID"), APP_ID);
    assert_eq!(installer("USERDATA"), pipette_fs::V04_USER_DATA_NAME);
    assert_eq!(installer("PRODUCTNAME"), APP_TITLE);
    assert_eq!(installer("MANUFACTURER"), COMPANY);
    assert_eq!(installer("COPYRIGHT"), COPYRIGHT);
    let package: serde_json::Value = serde_json::from_str(PACKAGE_JSON).unwrap();
    assert_eq!(installer("HOMEPAGE"), package["homepage"]);
    // An installed program is told by its uninstaller (pipette-fs).
    assert!(INSTALLER.contains(r#"WriteUninstaller "$INSTDIR\uninstall.exe""#));
}

#[test]
fn the_desktop_entry_names_the_program_and_its_windows() {
    assert_eq!(entry("Exec"), program());
    assert_eq!(entry("Icon"), program());
    assert_eq!(entry("Name"), APP_TITLE);
    assert_eq!(entry("StartupWMClass"), APP_ID);
    assert!(METAINFO.contains(r#"<launchable type="desktop-id">pipette-desktop.desktop</launchable>"#));
}

/// The value of `key` in the macOS app's Info.plist.
fn plist(key: &str) -> &str {
    let (_, rest) = PLIST.split_once(&format!("<key>{key}</key>")).unwrap();
    rest.split_once("<string>").unwrap().1.split_once("</string>").unwrap().0
}

/// The update replaces an installed app, whose permissions and login item go
/// by these names.
#[test]
fn the_macos_app_keeps_its_names() {
    assert_eq!(plist("CFBundleIdentifier"), APP_ID);
    assert_eq!((plist("CFBundleName"), plist("CFBundleDisplayName")), (APP_TITLE, APP_TITLE));
    assert_eq!(plist("CFBundleExecutable"), program());
    assert!(MAC.contains(r#"APP="$VOLUME/Pipette.app""#));
}

#[test]
fn every_package_carries_the_licences() {
    assert!(LICENCE_TABLES.contains(&format!("'dist/{NOTICES}'")));
    for (name, source) in [("LICENSE", "LICENSE_SRC"), (NOTICES, "NOTICES_SRC")] {
        assert!(INSTALLER.contains(&format!("File /a \"/oname={name}\" \"${{{source}}}\"")), "{name}");
        assert!(INSTALLER.contains(&format!("Delete \"$INSTDIR\\{name}\"")), "{name}");
    }
    assert!(MAC.contains(r#""$ROOT/LICENSE" "$NOTICES" "$ROOT/build/icon.icns" "$APP/Contents/Resources/""#));
    for name in ["LICENSE", NOTICES] {
        assert!(APPIMAGE.contains(&format!("\"$APPDIR/usr/share/doc/pipette/{name}\"")), "{name}");
    }
}

/// The job `name` of `workflow`, which the job `next` follows.
fn job<'a>(workflow: &'a str, name: &str, next: &str) -> &'a str {
    let start = workflow.find(&format!("\n  {name}:\n")).unwrap();
    let end = workflow.find(&format!("\n  {next}:\n")).unwrap();
    &workflow[start..end]
}

/// Without this a Windows program needs the Visual C++ runtime, which a PC
/// may lack; the runners that build it have it.
#[test]
fn the_windows_programs_link_the_c_runtime_and_are_checked_for_it() {
    for build in [job(RELEASE, "build", "test-installer"), job(CI, "gpui", "check")] {
        assert!(
            build.contains("CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS: -C target-feature=+crt-static")
        );
        let checked = build.find("pnpm exec tsx scripts/pe-imports/cli.ts").unwrap();
        for program in ["release/pipette.exe", "release/pipette-mcp.exe"] {
            assert!(build[checked..].contains(program), "{program}");
        }
    }
}

#[test]
fn the_release_writes_the_list_before_it_packs() {
    let build = job(RELEASE, "build", "test-installer");
    let listed = build.find("pnpm exec tsx scripts/third-party-licenses/cli.ts").unwrap();
    for packs in [
        "pnpm exec tsx scripts/package-windows/cli.ts",
        "bash scripts/package-macos.sh",
        "bash scripts/package-appimage.sh",
    ] {
        assert!(listed < build.find(packs).unwrap(), "{packs}");
    }
}
