// SPDX-License-Identifier: GPL-2.0-or-later
//! Ergonomics estimates, matrix wires, position keys and the matrix state
//! against the recorded results of the TypeScript modules.

mod common;

use common::*;
use pipette_js_json::Value;
use pipette_layout::ergonomics::*;
use pipette_layout::geometry::{key_label_font_size, keyboard_bounds, matrix_gutter};
use pipette_layout::matrix_state::parse_matrix_state;
use pipette_layout::matrix_wires::*;
use pipette_layout::{LayoutOptionValues, MatrixPos, encoder_pos_key, pos_key, visible_keys};

fn meta_values(pos: &str, meta: ErgonomicsMeta) -> Value {
    Value::Array(vec![
        s(pos),
        optional(meta.finger, |f| s(f.as_str())),
        optional(meta.hand, |h| s(h.as_str())),
        optional(meta.row, |r| s(r.as_str())),
    ])
}

#[test]
fn ergonomics_match() {
    let fixture = fixture("ergonomics.json");
    for case in list(&fixture) {
        let name = text(get(case, "name"));
        let keys = keys(get(case, "keys"));
        let gap = detect_split_gap(&keys);
        check(
            get(case, "splitGap"),
            &optional(gap, |g| object([("gap", n(g.gap)), ("midX", n(g.mid_x))])),
            &name,
        );

        let context = build_ergonomics_context(&keys);
        match (get(case, "context"), &context) {
            (Value::Null, None) => {}
            (expected, Some(ctx)) => {
                let clusters = array(list(get(expected, "clusters")), |cluster| {
                    array(list(cluster), |i| key_value(&keys[num(i) as usize]))
                });
                check(&clusters, &array(&ctx.row_clusters, |c| keys_value(c)), &name);
                check(get(expected, "thumb"), &array(&ctx.thumb_set, |p| s(&p.pos_key())), &name);
                check(get(expected, "splitMidX"), &optional(ctx.split_mid_x, n), &name);
                check(get(expected, "handMidX"), &n(ctx.hand_mid_x), &name);
                let missing = estimate_row_category_from_clusters(MatrixPos::new(99, 99), &ctx.row_clusters);
                check(get(case, "missingRow"), &optional(missing, |r| s(r.as_str())), &name);
            }
            (expected, None) => panic!("{name}: {expected:?}"),
        }

        let by_pos = build_ergonomics_by_pos(&keys);
        check(get(case, "byPos"), &array(&by_pos, |(pos, meta)| meta_values(&pos.pos_key(), *meta)), &name);
        // The one-key entry point gives what the map was built from. An encoder
        // key can replace the estimate of switch (0, 0).
        if let Some(key) =
            keys.iter().rev().find(|key| key.matrix_pos().is_some_and(|pos| pos != MatrixPos::new(0, 0)))
        {
            let pos = key.matrix_pos().expect("switch");
            assert_eq!(by_pos.get(&pos), Some(&estimate_ergonomics(key, &keys)), "{name}");
        }
    }
    assert_eq!(estimate_ergonomics(&Default::default(), &[]), ErgonomicsMeta::default());
}

#[test]
fn finger_names_round_trip() {
    for finger in FINGER_LIST {
        assert_eq!(FingerType::from_name(finger.as_str()), Some(finger));
        assert!(finger.as_str().starts_with(finger.hand().as_str()));
    }
    assert_eq!(FingerType::from_name("thumb"), None);
}

#[test]
fn position_keys_match() {
    let fixture = fixture("misc.json");
    for case in list(get(&fixture, "posKeys")) {
        let input = list(get(case, "input"));
        let (a, b) = (num(&input[0]), num(&input[1]));
        check(get(case, "pos"), &s(&pos_key(a, b)), "pos key");
        check(get(case, "encoder"), &s(&encoder_pos_key(a, b)), "encoder pos key");
    }
    for case in list(get(&fixture, "isPosKey")) {
        let value = text(&list(case)[0]);
        assert_eq!(Value::Bool(is_pos_key(&value)), list(case)[1], "{value:?}");
    }
}

#[test]
fn matrix_state_matches() {
    let fixture = fixture("misc.json");
    for case in list(get(&fixture, "matrix")) {
        let data: Vec<u8> = list(get(case, "data")).iter().map(|b| num(b) as u8).collect();
        let rows = num(get(case, "rows")) as u32;
        let cols = num(get(case, "cols")) as u32;
        let pressed = parse_matrix_state(&data, rows, cols);
        check(get(case, "pressed"), &array(&pressed, |p| s(&p.pos_key())), &format!("{rows}x{cols}"));
    }
}

fn wire_value(wire: &MatrixWire) -> Value {
    object([
        ("index", n(f64::from(wire.index))),
        ("points", array(&wire.points, |&(x, y)| object([("x", n(x)), ("y", n(y))]))),
        ("labels", array(&wire.labels, |l| object([("across", n(l.across)), ("line", n(l.line as f64))]))),
    ])
}

fn layout_value(layout: &MatrixWiresLayout) -> Value {
    object([
        ("rows", array(&layout.rows, wire_value)),
        ("cols", array(&layout.cols, wire_value)),
        (
            "nodes",
            array(&layout.nodes, |node| {
                object([("posKey", s(&node.pos.pos_key())), ("x", n(node.x)), ("y", n(node.y))])
            }),
        ),
        ("rowLineCount", n(layout.row_line_count as f64)),
        ("colLineCount", n(layout.col_line_count as f64)),
    ])
}

#[test]
fn matrix_wires_match() {
    let fixture = fixture("wires.json");
    let sets: Vec<_> = list(get(&fixture, "sets")).iter().map(keys).collect();
    for (i, case) in list(get(&fixture, "cases")).iter().enumerate() {
        let keys = &sets[num(get(case, "set")) as usize];
        let layout = build_matrix_wires(
            keys,
            &cells(get(case, "cells")),
            num(get(case, "scale")),
            num(get(case, "fontSize")),
        );
        let context = format!("case {i}");
        check_geometry(get(case, "layout"), &layout_value(&layout), keys, &context);
    }
}

#[test]
fn overlay_bounds_and_labels_match() {
    let fixture = fixture("wires.json");
    let sets: Vec<_> = list(get(&fixture, "sets")).iter().map(keys).collect();
    for case in list(get(&fixture, "overlays")) {
        let set = num(get(case, "set")) as usize;
        let scale = num(get(case, "scale"));
        let context = format!("set {set} at {scale}");
        let font_size = key_label_font_size(scale);
        let visible = visible_keys(&sets[set], &LayoutOptionValues::new());
        let layout = build_matrix_wires(&visible, &Default::default(), scale, font_size);
        let gutter = matrix_gutter(Some(&layout), scale);
        let b = keyboard_bounds(&visible, scale, gutter);
        check_geometry(
            get(case, "viewBox"),
            &numbers([b.origin_x, b.origin_y, b.width, b.height]),
            &sets[set],
            &context,
        );
        check(get(case, "strokeWidth"), &n(wire_stroke_width(scale)), &context);
        check(get(case, "nodeRadius"), &n(wire_node_radius(scale)), &context);

        let mut labels = Vec::new();
        for (axis, wires, band) in
            [(Axis::Row, &layout.rows, gutter.left), (Axis::Col, &layout.cols, gutter.top)]
        {
            for label in wires.iter().flat_map(|wire| &wire.labels) {
                let origin = (b.origin_x, b.origin_y);
                let (x, y) = wire_label_point(*label, axis, &layout, origin, band, font_size);
                labels.push(numbers([x, y]));
            }
        }
        check_geometry(get(case, "labels"), &Value::Array(labels), &sets[set], &context);
    }
}
