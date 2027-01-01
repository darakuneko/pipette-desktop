// SPDX-License-Identifier: GPL-2.0-or-later
//! The theme, the language and the zoom from the app config.

use std::path::Path;

use gpui_kit::TestAppContext;
use pipette_js_json::Value;
use pipette_ui::i18n::Translate as _;
use pipette_ui::state::app_state;
use pipette_ui::theme::{self, ActivePalette as _, ColorScheme, ThemeSelection};

use crate::rig::{start, start_in};
use crate::wire::Plug;

/// "Disconnect" in the sample Japanese pack.
const DISCONNECT: &str = "切断";
/// pipette-i18n's copy of the sample Japanese pack, whose texts the tests
/// expect.
const JAPANESE: &str =
    "src-tauri/crates/pipette-i18n/tests/fixtures/sample-packs/i18n/i18n-packs-Japanese.json";

fn repo(path: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    std::fs::read_to_string(root.join(path)).unwrap()
}

/// Installs a language pack and a theme pack as an import would, and gives
/// their ids.
fn install_packs(dir: &Path) -> (String, String) {
    let stores = pipette_services::stores::context(dir, std::sync::Arc::new(|_| {}));
    let parse = |text: &str| pipette_js_json::parse(text).unwrap();
    let japanese = parse(&repo(JAPANESE));
    let language = pipette_pack_stores::i18n::save_pack(
        &stores,
        pipette_pack_stores::i18n::SavePackInput { pack: Some(japanese), ..Default::default() },
    )
    .unwrap();
    let wave = parse(&repo("sample-packs/themes/kanagawa-wave.json"));
    let colors = pipette_pack_stores::theme::save_pack(
        &stores,
        pipette_pack_stores::theme::SaveThemeInput { pack: Some(wave), ..Default::default() },
    )
    .unwrap();
    let language = language.get("id").and_then(Value::as_str).unwrap().to_owned();
    let colors = colors.get("id").and_then(Value::as_str).unwrap().to_owned();
    (language, colors)
}

#[gpui_kit::test]
fn takes_theme_language_and_zoom_from_the_config(cx: &mut TestAppContext) {
    let dir = tempfile::TempDir::new().unwrap();
    let (language, colors) = install_packs(dir.path());
    let config = format!(r#"{{"theme": "pack:{colors}", "language": "pack:{language}", "zoomFactor": 80}}"#);
    std::fs::write(dir.path().join("config.json"), config).unwrap();
    let rig = start_in(cx, dir, Plug::new());

    cx.update(|cx| {
        assert!(matches!(theme::selection(cx), ThemeSelection::Pack { .. }));
        assert_eq!(cx.color_scheme(), ColorScheme::Dark);
        assert_eq!(cx.t("app.keyboardTab").as_ref(), "デバイス");
        assert_eq!(pipette_ui::zoom::zoom_factor(cx), 80);
    });
    rig.connect(cx);
    assert_eq!(rig.label(cx, "disconnect-button"), DISCONNECT);

    // Changed while running.
    cx.update(|cx| {
        let config = app_state(cx).config.clone();
        config.update(cx, |config, cx| {
            config.set("theme", Value::from("light"), cx);
            config.set("language", Value::from("builtin:en"), cx);
        });
    });
    rig.frame(cx);
    cx.update(|cx| assert_eq!(cx.color_scheme(), ColorScheme::Light));
    assert_eq!(rig.label(cx, "disconnect-button"), "Disconnect");
}

#[gpui_kit::test]
fn an_unknown_pack_follows_the_system(cx: &mut TestAppContext) {
    let _rig = start(cx, r#"{"theme": "pack:missing", "language": "pack:missing"}"#);
    cx.update(|cx| {
        assert_eq!(theme::selection(cx), &ThemeSelection::System);
        assert_eq!(cx.t("app.keyboardTab").as_ref(), "Device");
    });
}

#[gpui_kit::test]
fn the_removed_japanese_is_told_once(cx: &mut TestAppContext) {
    let rig = start(cx, r#"{"language": "ja"}"#);
    rig.wait(cx, "the notice", |rig, cx| rig.exists(cx, "ja-removed-banner"));
    rig.click(cx, "ja-removed-dismiss");
    rig.wait(cx, "the notice gone", |rig, cx| !rig.exists(cx, "ja-removed-banner"));
    let stored = std::fs::read_to_string(rig.dir.path().join("config.json")).unwrap();
    assert!(!stored.contains("ja-removed"), "{stored}");
}
