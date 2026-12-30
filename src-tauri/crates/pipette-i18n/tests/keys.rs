// SPDX-License-Identifier: GPL-2.0-or-later
//! The keys the TypeScript sources use, as recorded by
//! scripts/port-goldens/pipette-i18n-keys.ts, against english.json.

use pipette_i18n::{english_pack_body, flatten_translations};
use pipette_js_json::{Value, parse};

fn used(name: &str) -> Vec<String> {
    let fixture = parse(include_str!("fixtures/keys-used.json")).expect("the recorded keys");
    let Some(Value::Array(list)) = fixture.as_object().and_then(|object| object.get(name)) else {
        panic!("no list {name}")
    };
    list.iter().filter_map(Value::as_str).map(str::to_owned).collect()
}

/// Every key of english.json, the objects and the plural bases included.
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

/// Whether `key` fits `pattern`, where `*` stands for any non-empty text.
fn fits(pattern: &str, key: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == key,
        Some((head, tail)) => key.strip_prefix(head).is_some_and(|rest| {
            rest.char_indices()
                .skip(1)
                .map(|(at, _)| at)
                .chain([rest.len()])
                .any(|at| at > 0 && fits(tail, &rest[at..]))
        }),
    }
}

#[test]
fn every_key_written_in_the_sources_is_in_english() {
    let english = english_keys();
    let literals = used("literals");
    assert!(literals.len() > 1000, "{}", literals.len());
    let missing: Vec<_> = literals.iter().filter(|key| !english.contains(key)).collect();
    assert!(missing.is_empty(), "{missing:?}");
}

#[test]
fn every_key_built_from_a_template_can_name_one_in_english() {
    let english = english_keys();
    let missing: Vec<_> = used("templates")
        .into_iter()
        .filter(|pattern| !english.iter().any(|key| fits(pattern, key)))
        .collect();
    assert!(missing.is_empty(), "{missing:?}");
}
