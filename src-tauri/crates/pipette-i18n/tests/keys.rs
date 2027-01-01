// SPDX-License-Identifier: GPL-2.0-or-later
//! Every text key written in the sources of the workspace is in english.json.
//!
//! A key is a string literal that starts with a namespace of english.json and
//! a dot; one made by a format string (`sync.readiness.{}`) has to fit at
//! least one key. The unit tests of a source file are not read.

#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use pipette_i18n::{english_pack_body, flatten_translations};

/// Literals that look like keys and are none: fields of a settings file and
/// the app's identifier.
const NOT_KEYS: [&str; 4] = [
    "analyze.fingerAssignments",
    "analyze.goalHistory",
    "app.pipette.desktop",
    "app.pipette.desktop.SingleInstance",
];

/// The fake Hub names its requests as `keyLabels.list`.
const NOT_READ: &str = "pipette-hub/src/fake.rs";

/// The keys english.json holds: every text, every object above one, and the
/// name a plural is asked by.
fn english_keys() -> Vec<String> {
    let mut keys = Vec::new();
    for key in flatten_translations(english_pack_body()).keys() {
        let key = key.to_string_lossy().into_owned();
        if let Some(base) = key.strip_suffix("_one").or_else(|| key.strip_suffix("_other")) {
            keys.push(base.to_owned());
        }
        let mut prefix = key.as_str();
        while let Some((parent, _)) = prefix.rsplit_once('.') {
            keys.push(parent.to_owned());
            prefix = parent;
        }
        keys.push(key);
    }
    keys
}

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            sources(&path, found);
        } else if name.ends_with(".rs") && !name.ends_with("tests.rs") {
            found.push(path);
        }
    }
}

/// The string literals of the lines of `source` that are no comments, up to
/// its unit tests.
fn literals(source: &str) -> impl Iterator<Item = &str> {
    let code = source.split("#[cfg(test)]\nmod tests {").next().unwrap_or_default();
    code.lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        // A quote after a backslash would shift the pairs; no key has one.
        .flat_map(|line| line.split('"').skip(1).step_by(2))
}

/// The dot-separated parts of a literal that has the form of a key, each a
/// word or, in a format string, holding `{...}`.
fn parts(literal: &str) -> Option<Vec<&str>> {
    let parts: Vec<&str> = literal.split('.').collect();
    let word = |part: &&str| {
        let mut braces = 0;
        !part.is_empty()
            && part.chars().all(|c| match c {
                '{' => {
                    braces += 1;
                    true
                }
                '}' => {
                    braces -= 1;
                    true
                }
                c => braces > 0 || c.is_ascii_alphanumeric() || c == '_' || c == '-',
            })
            && braces == 0
    };
    (parts.len() > 1 && parts.iter().all(word)).then_some(parts)
}

/// Whether `key` fits `pattern`, whose every `{...}` stands for any non-empty
/// text.
fn fits(pattern: &str, key: &str) -> bool {
    let Some((head, rest)) = pattern.split_once('{') else { return pattern == key };
    let Some((_, tail)) = rest.split_once('}') else { return false };
    key.strip_prefix(head).is_some_and(|rest| {
        rest.char_indices().map(|(at, _)| at).chain([rest.len()]).skip(1).any(|at| fits(tail, &rest[at..]))
    })
}

#[test]
fn every_key_written_in_the_sources_is_in_english() {
    let english = english_keys();
    let namespaces: Vec<&str> =
        english.iter().filter_map(|key| key.split_once('.').map(|(namespace, _)| namespace)).collect();
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&crates).unwrap() {
        let src = entry.unwrap().path().join("src");
        if src.is_dir() {
            sources(&src, &mut files);
        }
    }
    let mut seen = 0;
    let mut missing = Vec::new();
    for file in files.iter().filter(|file| !file.ends_with(NOT_READ)) {
        let source = std::fs::read_to_string(file).unwrap();
        for literal in literals(&source) {
            let Some(parts) = parts(literal) else { continue };
            if !namespaces.contains(&parts[0]) || NOT_KEYS.contains(&literal) {
                continue;
            }
            seen += 1;
            if !english.iter().any(|key| fits(literal, key)) {
                missing.push(format!("{literal} ({})", file.display()));
            }
        }
    }
    // Far fewer would mean the sources were not read.
    assert!(seen > 1000, "{seen}");
    assert!(missing.is_empty(), "english.json lacks:\n{}", missing.join("\n"));
}
