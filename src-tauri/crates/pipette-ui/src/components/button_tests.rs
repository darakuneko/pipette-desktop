// SPDX-License-Identifier: GPL-2.0-or-later
//! The button variants against the class strings of the renderer, which these
//! tests read.

use std::collections::HashMap;

use gpui_kit::Rgba;

use super::{ButtonLook, ButtonVariant, Color};
use crate::theme::color::{hex, with_alpha};
use crate::theme::{ColorScheme, Palette};

fn source(path: &str) -> String {
    let path = format!("{}/../../../src/renderer/{path}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

/// The `const NAME = '...'` and template constants of a file, resolved.
fn constants(text: &str) -> HashMap<String, String> {
    let mut found = HashMap::<String, String>::new();
    for line in text.lines() {
        let line = line.trim_start_matches("export ");
        let Some((name, value)) = line.strip_prefix("const ").and_then(|line| line.split_once(" = ")) else {
            continue;
        };
        let value = value.trim();
        let Some(body) = value.get(1..value.len().saturating_sub(1)) else {
            continue;
        };
        if value.starts_with('\'') {
            found.insert(name.to_owned(), body.to_owned());
        } else if value.starts_with('`') {
            let mut body = body.to_owned();
            for (key, inner) in &found {
                body = body.replace(&format!("${{{key}}}"), inner);
            }
            found.insert(name.to_owned(), body);
        }
    }
    found
}

/// A palette in which every token has a colour of its own, so that a variant
/// naming the wrong token cannot pass by two tokens being alike.
fn distinct() -> Palette {
    let mut palette = Palette::builtin(ColorScheme::Light);
    for (index, name) in Palette::NAMES.iter().enumerate() {
        let index = u32::try_from(index).expect("few tokens");
        *palette.slot(name).expect("a token") = hex(0x010203 * (index + 1));
    }
    palette
}

/// Everything about a look, its colours resolved in `palette`.
#[derive(Debug, PartialEq)]
struct Seen {
    sizes: [f32; 6],
    nowrap: bool,
    colors: [Option<Rgba>; 6],
    disabled_opacity: Option<f32>,
    not_allowed: bool,
}

fn seen(look: ButtonLook, palette: &Palette) -> Seen {
    let of = |color: Option<Color>| color.map(|color| color(palette));
    Seen {
        sizes: [look.radius, look.pad_x, look.pad_y, look.text_size, look.line_height, look.weight],
        nowrap: look.nowrap,
        colors: [
            of(look.text),
            of(look.background),
            of(look.border),
            of(look.hover_text),
            of(look.hover_background),
            of(look.hover_border),
        ],
        disabled_opacity: look.disabled_opacity,
        not_allowed: look.not_allowed_when_disabled,
    }
}

/// What a class string describes; a class this does not know fails.
fn described(classes: &str, palette: &Palette) -> Seen {
    let mut seen = Seen {
        sizes: [0., 0., 0., 14., 20., 400.],
        nowrap: false,
        colors: [None; 6],
        disabled_opacity: None,
        not_allowed: false,
    };
    let [radius, pad_x, pad_y, text_size, line_height, weight] = &mut seen.sizes;
    let [text, background, border, hover_text, hover_background, hover_border] = &mut seen.colors;
    let color = |value: &str| {
        let (token, alpha) = match value.split_once('/') {
            Some((token, percent)) => (token, percent.parse::<f32>().expect("percent") / 100.),
            None => (value, 1.),
        };
        palette.get(token).map(|color| with_alpha(color, alpha))
    };
    let spacing = |value: &str| value.parse::<f32>().expect("a spacing step") * 4.;
    for class in classes.split_whitespace() {
        match class {
            "rounded" => *radius = 4.,
            "rounded-md" => *radius = 6.,
            "rounded-lg" => *radius = 8.,
            "text-xs" => (*text_size, *line_height) = (12., 16.),
            "text-sm" => (*text_size, *line_height) = (14., 20.),
            "leading-none" => *line_height = *text_size,
            "font-medium" => *weight = 500.,
            "font-semibold" => *weight = 600.,
            "whitespace-nowrap" => seen.nowrap = true,
            "disabled:cursor-not-allowed" => seen.not_allowed = true,
            // Layout, motion and the border's presence, which its colour shows.
            "border" | "flex" | "shrink-0" | "items-center" | "justify-center" | "gap-1"
            | "transition-colors" => {}
            _ => {
                if let Some(value) = class.strip_prefix("disabled:opacity-") {
                    seen.disabled_opacity = Some(value.parse::<f32>().expect("percent") / 100.);
                } else if let Some(value) = class.strip_prefix("px-") {
                    *pad_x = spacing(value);
                } else if let Some(value) = class.strip_prefix("py-") {
                    *pad_y = spacing(value);
                } else if let Some(value) = class.strip_prefix("p-") {
                    (*pad_x, *pad_y) = (spacing(value), spacing(value));
                } else if let Some(value) = class.strip_prefix("hover:bg-") {
                    *hover_background = Some(color(value).expect(class));
                } else if let Some(value) = class.strip_prefix("hover:border-") {
                    *hover_border = Some(color(value).expect(class));
                } else if let Some(value) = class.strip_prefix("hover:text-") {
                    *hover_text = Some(color(value).expect(class));
                } else if let Some(value) = class.strip_prefix("bg-") {
                    *background = Some(color(value).expect(class));
                } else if let Some(value) = class.strip_prefix("border-") {
                    *border = Some(color(value).expect(class));
                } else if let Some(value) = class.strip_prefix("text-") {
                    *text = Some(color(value).expect(class));
                } else {
                    panic!("unknown class {class}");
                }
            }
        }
    }
    seen
}

#[test]
fn the_token_variants_match() {
    let tokens = constants(&source("constants/ui-tokens.ts"));
    let palette = distinct();
    for (name, variant) in [
        ("BTN_PRIMARY", ButtonVariant::Primary),
        ("BTN_SECONDARY", ButtonVariant::Secondary),
        ("BTN_DANGER_OUTLINE", ButtonVariant::DangerOutline),
        ("BTN_DANGER", ButtonVariant::Danger),
        ("BTN_PRIMARY_XS", ButtonVariant::PrimaryXs),
        ("BTN_DANGER_XS", ButtonVariant::DangerXs),
        ("TOOLBAR_BTN_ACTIVE", ButtonVariant::ToolbarActive),
        ("TOOLBAR_BTN_INACTIVE", ButtonVariant::ToolbarInactive),
        ("BTN_TOGGLE_ACTIVE", ButtonVariant::ToggleActive),
        ("BTN_TOGGLE_INACTIVE", ButtonVariant::ToggleInactive),
        ("SEGMENT_TOGGLE_ACTIVE", ButtonVariant::SegmentActive),
        ("SEGMENT_TOGGLE_INACTIVE", ButtonVariant::SegmentInactive),
        ("BTN_ACCENT_OUTLINE", ButtonVariant::AccentOutline),
        ("BTN_ACCENT_OUTLINE_XS", ButtonVariant::AccentOutlineXs),
        ("BTN_PRIMARY_FOOTER", ButtonVariant::PrimaryFooter),
        ("PACK_TOOLBAR_BTN", ButtonVariant::PackToolbar),
    ] {
        assert_eq!(seen(variant.look(), &palette), described(&tokens[name], &palette), "{name}");
    }
}

#[test]
fn the_hub_row_variant_matches() {
    let tokens = constants(&source("components/editors/FavoriteHubActions.tsx"));
    let palette = distinct();
    let want = described(&tokens["HUB_BTN"], &palette);
    assert_eq!(seen(ButtonVariant::HubRow.look(), &palette), want);
}

#[test]
fn the_footer_variants_match() {
    let text = source("components/StatusBar.tsx");
    let tokens = constants(&text);
    let palette = distinct();
    // The disabled look is written at the button that can be disabled.
    let disabled = "disabled:cursor-not-allowed disabled:opacity-40";
    assert!(text.contains(disabled));
    let disconnect = text
        .split("data-testid=\"disconnect-button\"")
        .nth(1)
        .and_then(|rest| rest.split('"').nth(1))
        .expect("the disconnect button's classes");
    for (classes, variant) in [
        (tokens["TYPING_TEST_ACTIVE"].as_str(), ButtonVariant::StatusBarActive),
        (tokens["TYPING_TEST_INACTIVE"].as_str(), ButtonVariant::StatusBarInactive),
        (disconnect, ButtonVariant::StatusBarDanger),
    ] {
        let want = described(&format!("{classes} {disabled}"), &palette);
        assert_eq!(seen(variant.look(), &palette), want, "{variant:?}");
    }
}
