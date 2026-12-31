// SPDX-License-Identifier: GPL-2.0-or-later
//! The catalog against the app's i18next instance, as recorded by
//! scripts/port-goldens/pipette-i18n.ts from english.json and the packs of
//! sample-packs/i18n. Record again after either changes.

use std::path::PathBuf;

use pipette_i18n::{
    Args, Catalog, Span, build_subset_from_keys, compute_coverage, compute_coverage_sample,
    flatten_translations,
};
use pipette_js_json::{Object, Value, parse, stringify};

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn read(path: PathBuf) -> Value {
    let text = std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
    parse(&text).unwrap_or_else(|err| panic!("{}: {err}", path.display()))
}

fn fixture(name: &str) -> Value {
    read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name))
}

fn field<'a>(value: &'a Value, name: &str) -> &'a Value {
    value.as_object().and_then(|object| object.get(name)).unwrap_or_else(|| panic!("no field {name}"))
}

fn items(value: &Value) -> &[Value] {
    match value {
        Value::Array(items) => items,
        other => panic!("not a list: {}", stringify(other)),
    }
}

fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.to_string_lossy().into_owned(),
        other => panic!("not a text: {}", stringify(other)),
    }
}

fn texts(value: &Value) -> Vec<String> {
    items(value).iter().map(text).collect()
}

fn count(value: &Value) -> usize {
    match value {
        Value::Number(n) => format!("{n}").parse().expect("a count"),
        other => panic!("not a number: {}", stringify(other)),
    }
}

/// `[[name, "s" | "n" | "u", value], ...]`
fn args(value: &Value) -> Args {
    items(value).iter().fold(Args::new(), |args, entry| {
        let [name, kind, value] = &texts(entry)[..] else { panic!("an argument has three parts") };
        match kind.as_str() {
            "s" => args.with(name, value),
            "n" => args.with(name, value.parse::<f64>().expect("a number")),
            _ => args.with(name, None::<&str>),
        }
    })
}

fn catalogs(recorded: &Value) -> Vec<Catalog> {
    let packs = items(field(recorded, "packs")).iter().map(|pack| {
        let id = text(field(pack, "id"));
        let object = pack.as_object().expect("a pack");
        match object.get("file") {
            Some(file) => {
                Catalog::with_pack(&id, &read(repository().join("sample-packs/i18n").join(text(file))))
            }
            None => Catalog::with_pack(&id, field(pack, "body")),
        }
    });
    std::iter::once(Catalog::english()).chain(packs).collect()
}

fn report(failures: &[String]) {
    assert!(
        failures.is_empty(),
        "{} differ, the first of them:\n{}",
        failures.len(),
        failures.iter().take(30).cloned().collect::<Vec<_>>().join("\n")
    );
}

#[test]
fn every_message_is_what_i18next_resolves() {
    let recorded = fixture("i18next.json");
    let cases = items(field(&recorded, "cases"));
    let results = items(field(&recorded, "results"));
    let catalogs = catalogs(&recorded);
    assert_eq!(catalogs.len(), results.len());

    let english = items(&results[0]);
    let mut failures = Vec::new();
    for (catalog, expected) in catalogs.iter().zip(results) {
        let expected = items(expected);
        assert_eq!(cases.len(), expected.len());
        for (i, (case, expected)) in cases.iter().zip(expected).enumerate() {
            // `true` stands for the English result.
            let expected = if *expected == Value::Bool(true) { &english[i] } else { expected };
            let key = text(field(case, "key"));
            let args = args(field(case, "args"));
            let actual = if case.as_object().expect("a case").contains_key("list") {
                catalog
                    .t_list(&key, &args)
                    .map_or(Value::Null, |list| Value::Array(list.into_iter().map(Value::from).collect()))
            } else {
                Value::from(catalog.t(&key, &args))
            };
            if actual != *expected {
                failures.push(format!(
                    "{} {key:?} {:?}\n  i18next {}\n  catalog {}",
                    catalog.language(),
                    args,
                    stringify(expected),
                    stringify(&actual)
                ));
            }
        }
    }
    report(&failures);
}

fn span_json(span: &Span) -> Value {
    let mut object = Object::new();
    match span {
        Span::Text(text) => {
            object.insert("t", Value::from(text.as_str()));
        }
        Span::Tag { name, children } => {
            object.insert("tag", Value::from(name.as_str()));
            object.insert("children", Value::Array(children.iter().map(span_json).collect()));
        }
    }
    Value::Object(object)
}

#[test]
fn every_marked_up_message_has_the_nodes_of_trans() {
    let recorded = fixture("i18next.json");
    let rich = field(&recorded, "rich");
    let cases = items(field(rich, "cases"));
    let mut failures = Vec::new();
    for (catalog, expected) in catalogs(&recorded).iter().zip(items(field(rich, "results"))) {
        for (case, expected) in cases.iter().zip(items(expected)) {
            let key = text(field(case, "key"));
            let args = args(field(case, "args"));
            let spans = catalog.rich(&key, &args, &["hub"]);
            let actual = Value::Array(spans.iter().map(span_json).collect());
            if actual != *expected {
                failures.push(format!(
                    "{} {key:?} {:?}\n  Trans   {}\n  catalog {}",
                    catalog.language(),
                    args,
                    stringify(expected),
                    stringify(&actual)
                ));
            }
        }
    }
    report(&failures);
}

#[test]
fn coverage_and_the_subset_of_missing_keys_match() {
    let recorded = fixture("i18next.json");
    for case in items(field(&recorded, "coverage")) {
        let result = field(case, "result");
        let (pack, base) = (field(case, "pack"), field(case, "base"));
        let actual = match field(case, "limit") {
            Value::Null => compute_coverage(pack, base),
            limit => compute_coverage_sample(pack, base, count(limit)),
        };
        let name = stringify(result);
        assert_eq!(actual.total_keys, count(field(result, "totalKeys")), "{name}");
        assert_eq!(actual.covered_keys, count(field(result, "coveredKeys")), "{name}");
        assert_eq!(actual.missing_keys, texts(field(result, "missingKeys")), "{name}");
        assert_eq!(actual.excess_keys, texts(field(result, "excessKeys")), "{name}");
        assert_eq!(Value::Number(actual.coverage_ratio), *field(result, "coverageRatio"), "{name}");
    }
    for case in items(field(&recorded, "subsets")) {
        let subset = build_subset_from_keys(field(case, "base"), &texts(field(case, "keys")));
        assert_eq!(stringify(&Value::Object(subset)), text(field(case, "result")));
    }
    let odd = items(field(&recorded, "packs")).last().expect("a pack");
    let flat = flatten_translations(field(odd, "body"));
    assert_eq!(stringify(&Value::Object(flat)), stringify(field(&recorded, "flatten")));
}
