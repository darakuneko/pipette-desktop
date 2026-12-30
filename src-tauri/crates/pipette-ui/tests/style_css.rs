// SPDX-License-Identifier: GPL-2.0-or-later
//! The theme's values against src/renderer/style.css, which this test reads.

use std::collections::BTreeMap;

use gpui_kit::{Rems, Rgba};
use pipette_ui::metrics;
use pipette_ui::theme::color::{mix_srgb, parse_css_color, with_alpha};
use pipette_ui::theme::{ColorScheme, Palette};

/// The stylesheet without its comments.
fn stylesheet() -> String {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../src/renderer/style.css");
    let mut rest = std::fs::read_to_string(path).expect("style.css");
    let mut out = String::new();
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        let end = rest[start..].find("*/").expect("a closed comment") + start + 2;
        rest = rest[end..].to_owned();
    }
    out.push_str(&rest);
    out
}

/// The custom properties of the rule `selector`.
fn properties(css: &str, selector: &str) -> BTreeMap<String, String> {
    let start = css.find(&format!("\n{selector} {{")).unwrap_or_else(|| panic!("no rule {selector}"));
    let body = &css[start..];
    let body = &body[body.find('{').expect("a block") + 1..body.find('}').expect("a closed block")];
    body.split(';')
        .filter_map(|declaration| declaration.trim().strip_prefix("--"))
        .map(|declaration| {
            let (name, value) = declaration.split_once(':').expect("name: value");
            (name.trim().to_owned(), value.trim().to_owned())
        })
        .collect()
}

/// The colour a value stands for: a literal, `var(--x)` or a two-part
/// `color-mix(in srgb, ...)`.
fn evaluate(value: &str, rule: &BTreeMap<String, String>) -> Rgba {
    if let Some(name) = value.strip_prefix("var(--").and_then(|v| v.strip_suffix(')')) {
        return evaluate(&rule[name], rule);
    }
    if let Some(mix) = value.strip_prefix("color-mix(in srgb,").and_then(|v| v.strip_suffix(')')) {
        let (first, second) = mix.split_once(',').expect("two colours");
        let part = |text: &str| {
            let text = text.trim();
            match text.rsplit_once(' ').filter(|(_, share)| share.ends_with('%')) {
                Some((color, share)) => (
                    color.to_owned(),
                    Some(share.trim_end_matches('%').parse::<f32>().expect("a share") / 100.),
                ),
                None => (text.to_owned(), None),
            }
        };
        let (a, pa) = part(first);
        let (b, pb) = part(second);
        let pa = pa.expect("a share of the first colour");
        let color = |text: &str| match text {
            "transparent" => Rgba { r: 0., g: 0., b: 0., a: 0. },
            _ => evaluate(text, rule),
        };
        return mix_srgb(color(&a), pa, color(&b), pb.unwrap_or(1. - pa));
    }
    parse_css_color(value).unwrap_or_else(|| panic!("not a colour this test reads: {value}"))
}

fn assert_same(got: Rgba, want: Rgba, what: &str) {
    for (a, b) in [(got.r, want.r), (got.g, want.g), (got.b, want.b), (got.a, want.a)] {
        assert!((a - b).abs() < 0.002, "{what}: {got:?}, the stylesheet gives {want:?}");
    }
}

#[test]
fn every_token_matches_both_themes() {
    let css = stylesheet();
    for (selector, scheme) in [(":root", ColorScheme::Light), (".dark", ColorScheme::Dark)] {
        let rule = properties(&css, selector);
        let palette = Palette::builtin(scheme);
        for name in Palette::NAMES {
            let value = rule.get(*name).unwrap_or_else(|| panic!("{selector} has no --{name}"));
            assert_same(
                palette.get(name).expect("a token"),
                evaluate(value, &rule),
                &format!("{selector} --{name}"),
            );
        }
        for name in rule.keys() {
            assert!(Palette::NAMES.contains(&name.as_str()), "{selector} --{name} has no token");
        }
    }
}

#[test]
fn every_colour_utility_has_a_token() {
    let theme = properties(&stylesheet(), "@theme");
    for (name, value) in &theme {
        if let Some(token) = name.strip_prefix("color-") {
            assert!(Palette::NAMES.contains(&token), "--{name}");
            assert_eq!(value, &format!("var(--{token})"), "--{name}");
        }
    }
}

#[test]
fn the_scoped_rules_match() {
    let css = stylesheet();
    let rule = properties(&css, ":root");
    let picker = properties(&css, ".picker-hover-keys");
    let palette = Palette::builtin(ColorScheme::Light);
    assert_same(
        palette.picker_multi_selected(),
        evaluate(&picker["key-bg-multi-selected"], &rule),
        ".picker-hover-keys",
    );
    assert_same(palette.picker_multi_selected(), with_alpha(palette.accent, 0.2), "accent 20%");
    let simulated = properties(&css, ".remap-simulated");
    assert_eq!(simulated["key-label-remap"], "var(--key-label-simulated)");
    assert_eq!(palette.simulated().key_label_remap, palette.key_label_simulated);
}

#[test]
fn the_named_sizes_match() {
    let theme = properties(&stylesheet(), "@theme");
    let sizes: [(&str, Rems); 22] = [
        ("text-2xs", metrics::TEXT_2XS),
        ("text-3xs", metrics::TEXT_3XS),
        ("text-heading-md", metrics::TEXT_HEADING_MD),
        ("spacing-key", metrics::KEY_SIZE),
        ("width-modal-sm", metrics::MODAL_SM),
        ("width-modal-md", metrics::MODAL_MD),
        ("width-modal-notify", metrics::MODAL_NOTIFY),
        ("width-modal-typing", metrics::MODAL_TYPING),
        ("width-modal-lg", metrics::MODAL_LG),
        ("width-modal-data", metrics::MODAL_DATA),
        ("width-modal-goal", metrics::MODAL_GOAL),
        ("width-modal-app", metrics::MODAL_APP),
        ("width-modal-xl", metrics::MODAL_XL),
        ("width-modal-wide", metrics::MODAL_WIDE),
        ("width-modal-editor", metrics::MODAL_EDITOR),
        ("width-modal-2xl", metrics::MODAL_2XL),
        ("width-modal-3xl", metrics::MODAL_3XL),
        ("width-macro-editor", metrics::MACRO_EDITOR_WIDTH),
        ("width-data-sidebar", metrics::DATA_SIDEBAR_WIDTH),
        ("max-width-modal-vw", Rems(0.)),
        ("max-width-modal-xl-vw", Rems(0.)),
        ("height-modal-80vh", Rems(0.)),
    ];
    for (name, size) in sizes {
        if size.0 > 0. {
            assert_eq!(theme[name], format!("{}px", size.0 * metrics::REM_PX), "--{name}");
        }
    }
    for name in theme.keys().filter(|name| name.starts_with("width-") || name.starts_with("text-")) {
        assert!(
            name == "width-color-picker" || sizes.iter().any(|(known, _)| known == name),
            "--{name} has no constant"
        );
    }
    for (name, fraction) in [
        ("height-modal-70vh", metrics::MODAL_HEIGHT_70VH),
        ("height-modal-80vh", metrics::MODAL_HEIGHT_80VH),
        ("height-modal-90vh", metrics::MODAL_HEIGHT_90VH),
        ("max-height-modal-85vh", metrics::MODAL_HEIGHT_85VH),
    ] {
        assert_eq!(theme[name], format!("{}vh", (fraction * 100.).round()), "--{name}");
    }
    assert_eq!(theme["width-color-picker"], format!("{}rem", metrics::COLOR_PICKER_WIDTH.0));
    let settings = metrics::MODAL_SETTINGS_MAX_HEIGHT.0 * metrics::REM_PX;
    let data = metrics::MODAL_DATA_MAX_HEIGHT.0 * metrics::REM_PX;
    assert_eq!(theme["height-modal-settings"], format!("min({settings}px, 90vh)"));
    assert_eq!(theme["height-modal-data"], format!("min({data}px, 80vh)"));
}
