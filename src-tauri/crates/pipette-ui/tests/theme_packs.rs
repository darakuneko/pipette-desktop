// SPDX-License-Identifier: GPL-2.0-or-later
//! Every pack of sample-packs/themes loads and lays its colours over the
//! built-in palette.

use pipette_js_json::Value;
use pipette_ui::theme::color::parse_css_color;
use pipette_ui::theme::{ColorScheme, Palette, ThemePack};

#[test]
fn every_sample_pack_loads() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../sample-packs/themes");
    let mut count = 0;
    for entry in std::fs::read_dir(dir).expect("sample-packs/themes") {
        let path = entry.expect("an entry").path();
        let text = std::fs::read_to_string(&path).expect("a pack");
        let pack = ThemePack::from_json(&text).unwrap_or_else(|error| panic!("{path:?}: {error}"));
        let palette = pack.palette();
        let value = pipette_js_json::parse(&text).expect("JSON");
        let colors =
            value.as_object().and_then(|o| o.get("colors")).and_then(Value::as_object).expect("colors");
        let mut seen = 0;
        for name in Palette::NAMES {
            if let Some(Value::String(color)) = colors.get(name) {
                let want = parse_css_color(&color.to_string_lossy()).expect("a colour");
                assert_eq!(palette.get(name), Some(want), "{path:?} --{name}");
                seen += 1;
            }
        }
        assert!(seen >= 35, "{path:?}: {seen}");
        let builtin = Palette::builtin(pack.scheme);
        assert_eq!(palette.surface_hover, builtin.surface_hover, "{path:?}");
        if pack.color("wire-row").is_none() {
            assert_eq!(palette.wire_row, palette.accent, "{path:?}");
        }
        let scheme = value.as_object().and_then(|o| o.get("colorScheme")).and_then(Value::as_str);
        assert_eq!(pack.scheme == ColorScheme::Dark, scheme == Some("dark"), "{path:?}");
        count += 1;
    }
    assert!(count >= 16, "{count} packs");
}
