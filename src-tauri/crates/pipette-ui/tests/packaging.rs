// SPDX-License-Identifier: GPL-2.0-or-later
//! The names the packages rest on (the program's, the application id and the
//! desktop entry's) and the licences each package carries.

#![allow(clippy::unwrap_used)]

use std::path::Path;

use pipette_ui::app::{APP_ID, APP_TITLE};

const DESKTOP: &str = include_str!("../packaging/linux/pipette-desktop.desktop");
const METAINFO: &str = include_str!("../../../../build/linux/app.pipette.desktop.metainfo.xml");
/// The Tauri app, whose installations the packages replace.
const TAURI: &str = include_str!("../../../tauri.conf.json");
/// What the Windows installer and the macOS app add to it.
const BUNDLE: &str = include_str!("../../../tauri.gpui.conf.json");
const APPIMAGE: &str = include_str!("../../../../scripts/package-appimage.sh");
const RELEASE: &str = include_str!("../../../../.github/workflows/release.yml");
const CI: &str = include_str!("../../../../.github/workflows/ci.yml");
const LICENCE_TABLES: &str = include_str!("../../../../scripts/third-party-licenses/tables.ts");
/// The list of the third-party software, written into dist/.
const NOTICES: &str = "THIRD-PARTY-LICENSES.txt";

fn entry(key: &str) -> &str {
    let prefix = format!("{key}=");
    DESKTOP.lines().find_map(|line| line.strip_prefix(&prefix)).unwrap()
}

fn tauri(key: &str) -> String {
    let config: serde_json::Value = serde_json::from_str(TAURI).unwrap();
    config[key].as_str().unwrap().to_owned()
}

#[test]
fn the_program_keeps_the_names_of_the_tauri_app() {
    let program = Path::new(env!("CARGO_BIN_EXE_pipette")).file_stem().unwrap();
    assert_eq!(program.to_str(), Some(tauri("mainBinaryName").as_str()));
    assert_eq!(APP_ID, tauri("identifier"));
    assert_eq!(APP_TITLE, tauri("productName"));
}

#[test]
fn the_desktop_entry_names_the_program_and_its_windows() {
    assert_eq!(entry("Exec"), tauri("mainBinaryName"));
    assert_eq!(entry("Icon"), tauri("mainBinaryName"));
    assert_eq!(entry("Name"), APP_TITLE);
    assert_eq!(entry("StartupWMClass"), APP_ID);
    assert!(METAINFO.contains(r#"<launchable type="desktop-id">pipette-desktop.desktop</launchable>"#));
}

#[test]
fn every_package_carries_the_licences() {
    assert!(LICENCE_TABLES.contains(&format!("'dist/{NOTICES}'")));
    let config: serde_json::Value = serde_json::from_str(BUNDLE).unwrap();
    let resources = &config["bundle"]["resources"];
    assert_eq!(resources["../LICENSE"], "LICENSE");
    assert_eq!(resources[format!("../dist/{NOTICES}")], NOTICES);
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
    for build in [job(RELEASE, "build", "build-tauri"), job(CI, "gpui", "check")] {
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
    let build = job(RELEASE, "build", "build-tauri");
    let listed = build.find("pnpm exec tsx scripts/third-party-licenses/cli.ts").unwrap();
    for packs in ["pnpm exec tauri bundle --ci", "run: bash scripts/package-appimage.sh"] {
        assert!(listed < build.find(packs).unwrap(), "{packs}");
    }
}
