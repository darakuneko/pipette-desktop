// SPDX-License-Identifier: GPL-2.0-or-later
//! Outlines, rotation, label positions and bounds against the recorded
//! results of the TypeScript modules and the rendered keyboard components.

mod common;

use common::*;
use pipette_js_json::Value;
use pipette_layout::geometry::*;
use pipette_layout::key_labels::*;
use pipette_layout::matrix_wires::{col_label_pitch, row_label_pitch};
use pipette_layout::rect_union::*;
use pipette_layout::{KleKey, rotate_point, visible_keys};

fn point((x, y): Point) -> Value {
    numbers([x, y])
}

fn points(value: &Value) -> Vec<Point> {
    list(value).iter().map(|p| (num(&list(p)[0]), num(&list(p)[1]))).collect()
}

#[test]
fn constants_match() {
    let fixture = fixture("constants.json");
    for (name, value) in [
        ("keyUnit", KEY_UNIT),
        ("keySpacing", KEY_SPACING),
        ("keyFaceInset", KEY_FACE_INSET),
        ("keyRoundness", KEY_ROUNDNESS),
        ("keyboardPadding", KEYBOARD_PADDING),
    ] {
        check(get(&fixture, name), &n(value), name);
    }
    for entry in list(get(&fixture, "fontSizes")) {
        let scale = num(&list(entry)[0]);
        check(&list(entry)[1], &n(key_label_font_size(scale)), "font size");
    }
    for entry in list(get(&fixture, "pitches")) {
        let font_size = num(&list(entry)[0]);
        check(&list(entry)[1], &n(row_label_pitch(font_size)), "row pitch");
        check(&list(entry)[2], &n(col_label_pitch(font_size)), "col pitch");
    }
}

#[test]
fn rect_unions_match() {
    let fixture = fixture("rect-union.json");
    for case in list(get(&fixture, "unions")) {
        let r: Vec<f64> = list(get(case, "rects")).iter().map(num).collect();
        let context = format!("{r:?}");
        let a = Rect { x: r[0], y: r[1], w: r[2], h: r[3] };
        let b = Rect { x: r[4], y: r[5], w: r[6], h: r[7] };
        let polygon = compute_union_polygon(a, b);
        check(get(case, "polygon"), &array(polygon.iter().copied(), point), &context);
        let inset = inset_axis_aligned_polygon(&polygon, 1.5);
        check(get(case, "inset"), &array(inset, point), &context);
        let path = svg_path(&compute_union_path(a, b, 4.32, 0.0));
        check(get(case, "path"), &s(&path), &context);
        let path = svg_path(&compute_union_path(a, b, 4.32, 1.588));
        check(get(case, "insetPath"), &s(&path), &context);
    }
    for case in list(get(&fixture, "polygons")) {
        let vertices = points(get(case, "vertices"));
        let path = svg_path(&polygon_to_path(&vertices, num(get(case, "r"))));
        check(get(case, "path"), &s(&path), &format!("{vertices:?}"));
    }
}

#[test]
fn rotation_matches() {
    let fixture = fixture("rotation.json");
    let cases = list(&fixture);
    assert!(cases.len() > 2000);
    for case in cases {
        let v: Vec<f64> = list(case).iter().map(num).collect();
        let (x, y) = rotate_point(v[0], v[1], v[2], v[3], v[4]);
        check_rotated(&numbers([v[5], v[6]]), &numbers([x, y]), &format!("angle {}", v[2]));
    }
}

fn face_value(shape: FaceShape) -> Value {
    match shape {
        FaceShape::Path(path) => object([("path", s(&svg_path(&path)))]),
        FaceShape::Rect { rect, corner } => {
            object([("rect", numbers([rect.x, rect.y, rect.w, rect.h, corner]))])
        }
    }
}

fn anchors(anchors: Vec<LabelAnchor>) -> Value {
    array(anchors, |a| numbers([a.x, a.y, a.font_size]))
}

/// The SVG transform the widgets put on a rotated key.
fn transform(rotation: Option<Rotation>) -> Value {
    let f = |v: f64| {
        let mut out = String::new();
        pipette_js_json::write_number(&mut out, v);
        out
    };
    optional(rotation, |r| {
        s(&format!(
            "translate({}, {}) rotate({}) translate({}, {})",
            f(r.cx),
            f(r.cy),
            f(r.degrees),
            f(-r.cx),
            f(-r.cy)
        ))
    })
}

fn mask_value(mask: MaskRect) -> Value {
    numbers([mask.rect.x, mask.rect.y, mask.rect.w, mask.rect.h, mask.corner])
}

fn widget_value(key: &KleKey, scale: f64) -> Value {
    let plain = array(1..=5, |parts| anchors(key_label_anchors(key, scale, parts)));
    let masked = array(1..=3, |parts| {
        object([
            ("outer", anchors(mask_outer_label_anchors(key, scale, parts))),
            ("inner", anchors(mask_inner_label_anchors(key, scale, parts))),
        ])
    });
    object([
        ("face", face_value(key_face_shape(key, scale))),
        ("transform", transform(key_rotation(key, scale))),
        ("inner", optional(mask_inner_rect(key, scale), mask_value)),
        ("plain", plain),
        ("masked", masked),
        ("corners", array(key_corners(key, KEY_UNIT * scale, KEY_SPACING * scale), point)),
        ("center", point(key_center(key, scale))),
    ])
}

fn encoder_value(key: &KleKey, scale: f64) -> Value {
    let circle = encoder_face_shape(key, scale);
    let mask = encoder_mask(key, scale);
    object([
        ("circle", numbers([circle.cx, circle.cy, circle.r])),
        ("transform", transform(key_rotation(key, scale))),
        ("plain", array(1..=3, |parts| anchors(encoder_label_anchors(key, scale, parts)))),
        (
            "mask",
            object([
                ("clipRadius", n(mask.clip_radius)),
                ("inner", mask_value(mask.inner)),
                ("labels", anchors(vec![mask.outer_label, mask.inner_label])),
            ]),
        ),
    ])
}

#[test]
fn key_shapes_and_label_positions_match() {
    let fixture = fixture("widgets.json");
    let (mut paths, mut encoders, mut rotated) = (0, 0, 0);
    for case in list(&fixture) {
        let key = key(get(case, "key"));
        let scale = num(get(case, "scale"));
        let context = format!("{key:?} at {scale}");
        rotated += usize::from(key.rotation != 0.0);
        if key.is_encoder() {
            encoders += 1;
            check(get(case, "encoder"), &encoder_value(&key, scale), &context);
        } else {
            paths += usize::from(matches!(key_face_shape(&key, scale), FaceShape::Path(_)));
            let expected = get(case, "widget");
            let actual = widget_value(&key, scale);
            for member in ["face", "transform", "inner", "plain", "masked"] {
                check(get(expected, member), get(&actual, member), &context);
            }
            // The corners and center of a rotated key went through rotation.
            for member in ["corners", "center"] {
                let key = std::slice::from_ref(&key);
                check_geometry(get(expected, member), get(&actual, member), key, &context);
            }
        }
    }
    assert!(paths > 0 && encoders > 0 && rotated > 0, "{paths} {encoders} {rotated}");
}

#[test]
fn keyboard_bounds_match() {
    let fixture = fixture("bounds.json");
    for set in list(&fixture) {
        let name = text(get(set, "name"));
        let keys = keys(get(set, "keys"));
        for case in list(get(set, "cases")) {
            let options = options(get(case, "options"));
            let scale = num(get(case, "scale"));
            let context = format!("{name} {options:?} at {scale}");
            let visible = visible_keys(&keys, &options);
            check_geometry(
                get(case, "visible"),
                &array(&visible, |k| numbers([k.x, k.y, k.rotation_x, k.rotation_y])),
                &keys,
                &context,
            );
            let b = keyboard_bounds(&visible, scale, Gutter::default());
            check_geometry(
                get(case, "viewBox"),
                &numbers([b.origin_x, b.origin_y, b.width, b.height]),
                &keys,
                &context,
            );
        }
    }
}
