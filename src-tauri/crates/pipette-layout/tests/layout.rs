// SPDX-License-Identifier: GPL-2.0-or-later
//! Parsing, definitions, layout options and key filtering against the
//! recorded results of the TypeScript modules.

mod common;

use std::borrow::Cow;

use common::*;
use pipette_js_json::Value;
use pipette_layout::{
    KeyboardDefinition, KleError, LayoutLabel, LayoutOptionValues, decode_layout_options,
    filter_visible_keys, option_bits, pack_layout_options, parse_definition_layout, parse_kle,
    parse_layout_labels, reposition_layout_keys, unpack_layout_options, visible_keys,
};

#[test]
fn parse_kle_matches() {
    let fixture = fixture("parser.json");
    let cases = list(&fixture);
    assert!(cases.len() > 40);
    for case in cases {
        let input = text(get(case, "input"));
        let rows = pipette_js_json::parse(&input).expect("input");
        let result = parse_kle(list(&rows));
        let expected = get(case, "result").as_object().expect("result");
        match (expected.get("ok"), result) {
            (Some(ok), Ok(layout)) => {
                let ok = array(list(ok), normalized);
                check(&ok, &keys_value(&layout.keys), &input);
            }
            (None, Err(error)) => {
                let message = text(expected.get("error").expect("error"));
                match error {
                    KleError::RotationNotFirst => assert_eq!(message, error.to_string()),
                    KleError::UnknownAlignment => assert!(message.contains("undefined"), "{message}"),
                    KleError::TextColorNotString => assert!(message.contains("split"), "{message}"),
                    KleError::RowsNotIterable | KleError::TooManyKeys | KleError::GeometryOutOfRange => {
                        panic!("{input}: {message}")
                    }
                }
            }
            (_, result) => panic!("{input}: {result:?}"),
        }
    }
}

fn optional_text(value: Option<&str>) -> Value {
    optional(value, s)
}

#[test]
fn definitions_match() {
    let fixture = fixture("definitions.json");
    for case in list(&fixture) {
        let name = text(get(case, "source"));
        let json = text(get(case, "json"));
        let definition = KeyboardDefinition::from_json(&json).expect("definition");

        let stringified = text(get(case, "stringified"));
        assert_eq!(pipette_js_json::stringify(definition.as_value()), stringified, "{name}");

        check(get(case, "name"), &optional_text(definition.name()), &name);
        check(get(case, "rows"), &optional(definition.rows(), n), &name);
        check(get(case, "cols"), &optional(definition.cols(), n), &name);
        check(get(case, "labelCount"), &optional(definition.layout_labels(), |l| n(l.len() as f64)), &name);
        check(get(case, "lighting"), &optional_text(definition.lighting()), &name);
        check(get(case, "midi"), &optional_text(definition.vial_midi()), &name);
        check(get(case, "layerCount"), &optional(definition.layer_count(), n), &name);
        let custom = optional(definition.custom_keycodes(), |custom| {
            array(custom, |c| {
                object([
                    ("name", optional_text(c.name.as_deref())),
                    ("title", optional_text(c.title.as_deref())),
                    ("shortName", optional_text(c.short_name.as_deref())),
                ])
            })
        });
        check(get(case, "custom"), &custom, &name);

        let expected = get(case, "layout").as_object().expect("layout");
        match parse_definition_layout(&definition) {
            Ok(parsed) => {
                let keys = expected.get("keys").expect("keys");
                let keys = match keys {
                    Value::Null => Value::Null,
                    keys => array(list(keys), normalized),
                };
                check(&keys, &optional(parsed.layout, |l| keys_value(&l.keys)), &name);
                check(
                    expected.get("encoderCount").expect("count"),
                    &n(f64::from(parsed.encoder_count)),
                    &name,
                );
                check(
                    expected.get("encoderIdx").expect("idx"),
                    &array(parsed.encoder_idx, |i| n(f64::from(i))),
                    &name,
                );
            }
            Err(error) => assert!(expected.get("error").is_some(), "{name}: {error}"),
        }
    }
}

#[test]
fn definition_name_of_a_missing_or_null_member_is_none() {
    for json in ["{}", r#"{"name":null}"#] {
        assert_eq!(KeyboardDefinition::from_json(json).expect("definition").name(), None);
    }
    let odd = KeyboardDefinition::from_json(r#"{"name":5}"#).expect("definition");
    assert_eq!(odd.name(), Some("5"));
}

#[test]
fn virtual_device_fixture_is_the_shipped_definition() {
    let compressed = include_bytes!("../../pipette-virtual-device/data/definition.lzma");
    let mut json = Vec::new();
    lzma_rs::lzma_decompress(&mut &compressed[..], &mut json).expect("lzma");
    let fixture = fixture("definitions.json");
    let recorded = list(&fixture)
        .iter()
        .find(|case| text(get(case, "source")) == "virtual-device")
        .expect("virtual device case");
    assert_eq!(text(get(recorded, "json")).as_bytes(), json);
}

fn option_values(values: &LayoutOptionValues) -> Value {
    array(values, |(&index, &value)| numbers([f64::from(index), f64::from(value)]))
}

#[test]
fn layout_options_match() {
    let fixture = fixture("layout-options.json");
    for case in list(&fixture) {
        let raw = get(case, "labels");
        let context = pipette_js_json::stringify(raw);
        let labels: Vec<LayoutLabel> = list(raw).iter().map(LayoutLabel::from_value).collect();
        let options = parse_layout_labels(Some(&labels));
        check(get(case, "bits"), &array(&options, |o| n(f64::from(option_bits(o)))), &context);
        for entry in list(get(case, "cases")) {
            let packed = num(get(entry, "packed")) as i64;
            let context = format!("{context} {packed}");
            check(get(entry, "decoded"), &option_values(&decode_layout_options(packed, &labels)), &context);
            let unpacked = unpack_layout_options(packed, &options);
            check(get(entry, "unpacked"), &option_values(&unpacked), &context);
            check(get(entry, "repacked"), &n(f64::from(pack_layout_options(&unpacked, &options))), &context);
        }
        let wide = options.iter().map(|o| (o.index, o.index + 5)).collect();
        check(get(case, "packedWide"), &n(f64::from(pack_layout_options(&wide, &options))), &context);
    }
    assert!(parse_layout_labels(None).is_empty());
}

#[test]
fn reposition_and_filter_match() {
    let fixture = fixture("filter.json");
    let mut count = 0;
    for set in list(&fixture) {
        let name = text(get(set, "name"));
        let keys = keys(get(set, "keys"));
        for case in list(get(set, "cases")) {
            let options = options(get(case, "options"));
            let context = format!("{name} {options:?}");
            let moved = reposition_layout_keys(&keys, &options);
            assert_eq!(Value::Bool(matches!(moved, Cow::Borrowed(_))), *get(case, "same"), "{context}");
            check_geometry(
                get(case, "moved"),
                &array(moved.iter(), |k| numbers([k.x, k.y, k.rotation_x, k.rotation_y])),
                &keys,
                &context,
            );
            let picked = |indices: &Value, from: &[pipette_layout::KleKey]| {
                array(list(indices), |i| key_value(&from[num(i) as usize]))
            };
            check(
                &picked(get(case, "visible"), &moved),
                &keys_value(&visible_keys(&keys, &options)),
                &context,
            );
            check(
                &picked(get(case, "filtered"), &keys),
                &keys_value(&filter_visible_keys(&keys, &options)),
                &context,
            );
            count += 1;
        }
    }
    assert!(count > 150, "{count}");
}
