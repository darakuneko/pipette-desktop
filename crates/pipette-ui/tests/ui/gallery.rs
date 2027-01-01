// SPDX-License-Identifier: GPL-2.0-or-later
//! The gallery (examples/gallery) shows all of the design: each colour token,
//! each size of `metrics.rs`, each component and each kind of one. Read from
//! the sources, since the gallery is not built with the tests.

#![allow(clippy::unwrap_used)]

use std::path::Path;

const GALLERY: [&str; 3] = [
    include_str!("../../examples/gallery/main.rs"),
    include_str!("../../examples/gallery/scenes.rs"),
    include_str!("../../examples/gallery/tokens.rs"),
];
const METRICS: &str = include_str!("../../src/metrics.rs");
const COMPONENTS: &str = include_str!("../../src/components/mod.rs");

/// What the components module exports that is not a control of its own.
const NOT_SHOWN: [&str; 11] = [
    "Describe",
    "ERROR_DISMISS",
    "NumberEvent",
    "Placed",
    "SelectTag",
    "SliderEvent",
    "SliderValue",
    "bubble_position",
    "cached_view",
    "layered",
    "modal_open",
];

/// Whether the gallery's code names `path` as a whole.
fn shown(path: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    GALLERY.iter().flat_map(|source| source.lines()).any(|line| {
        let code = line.trim_start();
        !code.starts_with("//")
            && code
                .match_indices(path)
                .any(|(at, _)| !code[..at].ends_with(part) && !code[at + path.len()..].starts_with(part))
    })
}

/// The names the components module exports to everyone.
fn exported() -> Vec<&'static str> {
    COMPONENTS
        .split(';')
        .filter_map(|item| item.trim_start().strip_prefix("pub use "))
        .flat_map(|item| item.split_once("::").unwrap().1.trim_matches(['{', '}']).split(','))
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect()
}

/// The variants of every `pub enum` in the components' sources, as the code
/// writes them.
fn kinds() -> Vec<String> {
    let mut kinds = Vec::new();
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/components");
    for entry in std::fs::read_dir(sources).unwrap() {
        let source = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        for item in source.split("\npub enum ").skip(1) {
            let (name, body) = item.split_once(" {\n").unwrap();
            let body = body.split_once("\n}").unwrap().0;
            kinds.extend(
                body.lines()
                    .filter_map(|line| line.strip_prefix("    "))
                    .filter(|line| line.starts_with(char::is_uppercase))
                    .map(|line| (name, line.split(['(', ',', ' ']).next().unwrap()))
                    .filter(|(name, _)| !NOT_SHOWN.contains(name))
                    .map(|(name, kind)| format!("{name}::{kind}")),
            );
        }
    }
    kinds
}

#[test]
fn the_gallery_shows_all_of_the_design() {
    let sizes = METRICS
        .lines()
        .filter_map(|line| line.strip_prefix("pub const ")?.split_once(": Rems").map(|(name, _)| name));
    let components = exported();
    let kinds = kinds();
    assert!(components.contains(&"Button") && kinds.iter().any(|kind| kind == "TabStyle::Overlay"));

    let missing: Vec<&str> = ["Palette::NAMES", "ButtonVariant::ALL", "IconName::ALL"]
        .into_iter()
        .chain(["Elevation::Tooltip", "Elevation::Dropdown", "Elevation::Modal"])
        .chain(sizes)
        .chain(components.iter().copied().filter(|name| !NOT_SHOWN.contains(name)))
        .chain(kinds.iter().map(String::as_str))
        .filter(|name| !shown(name))
        .collect();
    assert!(missing.is_empty(), "not in examples/gallery: {missing:#?}");
}

/// A name that is gone leaves the list of exceptions.
#[test]
fn every_exception_is_still_exported() {
    let components = exported();
    for name in NOT_SHOWN {
        assert!(components.contains(&name), "{name}");
    }
}
