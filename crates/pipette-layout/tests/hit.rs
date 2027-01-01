// SPDX-License-Identifier: GPL-2.0-or-later
//! Outlines, rotation and hit testing of the drawing.

mod common;

use common::{fixture, get, keys, list, options, text};
use pipette_layout::geometry::*;
use pipette_layout::hit::hit_test;
use pipette_layout::rect_union::{PathSegment, Point, svg_path};
use pipette_layout::{EncoderPos, KeyPosition, KleKey, MatrixPos, parse_kle, rotate_point, visible_keys};

fn layout(rows: &str) -> Vec<KleKey> {
    let rows = pipette_js_json::parse(rows).expect("json");
    parse_kle(list(&rows)).expect("layout").keys
}

fn hit(keys: &[KleKey], point: Point) -> Option<usize> {
    hit_test(keys, 1.0, point, None).map(|hit| hit.index)
}

/// A point given in key units.
fn units(x: f64, y: f64) -> Point {
    (x * KEY_UNIT, y * KEY_UNIT)
}

#[test]
fn a_rectangle_outline_has_four_rounded_corners() {
    let keys = layout(r#"[["0,0"]]"#);
    let shape = key_face_shape(&keys[0], 1.0);
    let FaceShape::Rect { rect, corner } = shape else { panic!("{shape:?}") };
    let outline = shape.outline();
    let arcs = outline.iter().filter(|s| matches!(s, PathSegment::ArcTo { .. })).count();
    assert_eq!(arcs, 4);
    assert_eq!(outline[0], PathSegment::MoveTo((rect.x + corner, rect.y)));
    let empty = FaceShape::Rect { rect: pipette_layout::rect_union::Rect { w: 0.0, ..rect }, corner };
    assert!(empty.outline().is_empty());

    let iso = layout(r#"[[{"w":1.25,"h":2,"w2":1.5,"h2":1,"x2":-0.25},"0,0"]]"#);
    let shape = key_face_shape(&iso[0], 1.0);
    let FaceShape::Path(path) = &shape else { panic!("{shape:?}") };
    assert_eq!(svg_path(&shape.outline()), svg_path(path));
}

#[test]
fn hit_test_follows_rounded_corners_and_gaps() {
    let keys = layout(r#"[["0,0","0,1"]]"#);
    assert_eq!(hit(&keys, units(0.5, 0.5)), Some(0));
    assert_eq!(hit(&keys, units(1.5, 0.5)), Some(1));
    // Between the two faces.
    assert_eq!(hit(&keys, (KEY_UNIT - KEY_SPACING / 2.0, KEY_UNIT / 2.0)), None);
    let FaceShape::Rect { rect, corner } = key_face_shape(&keys[0], 1.0) else { panic!() };
    let right = rect.x + rect.w;
    let bottom = rect.y + rect.h;
    for (x, y, dx, dy) in [
        (rect.x, rect.y, 1.0, 1.0),
        (right, rect.y, -1.0, 1.0),
        (right, bottom, -1.0, -1.0),
        (rect.x, bottom, 1.0, -1.0),
    ] {
        // Just inside the square corner, but past the arc.
        let near = corner * 0.1;
        assert_eq!(hit(&keys, (x + dx * near, y + dy * near)), None, "{x},{y}");
        let inside = corner * 0.4;
        assert_eq!(hit(&keys, (x + dx * inside, y + dy * inside)), Some(0), "{x},{y}");
    }
}

#[test]
fn hit_test_follows_the_iso_enter_shape() {
    let keys = layout(r#"[[{"x":0.25,"w":1.25,"h":2,"w2":1.5,"h2":1,"x2":-0.25},"0,0"]]"#);
    // The part sticking out to the left at the top, and the stem below.
    assert_eq!(hit(&keys, units(0.1, 0.5)), Some(0));
    assert_eq!(hit(&keys, units(1.0, 1.5)), Some(0));
    // The notch under the part sticking out.
    assert_eq!(hit(&keys, units(0.1, 1.5)), None);
    assert_eq!(hit(&keys, units(1.6, 0.5)), None);
}

#[test]
fn hit_test_rotates_the_point_back() {
    let keys = layout(r#"[[{"r":90,"rx":2,"ry":2},"0,0"]]"#);
    let rotation = key_rotation(&keys[0], 1.0).expect("rotated");
    let center = units(2.5, 2.5);
    let drawn = rotation.apply(center);
    assert!(drawn.0 < 2.0 * KEY_UNIT, "{drawn:?}");
    assert_eq!(hit(&keys, drawn), Some(0));
    assert_eq!(hit(&keys, center), None);
    let found = hit_test(&keys, 1.0, drawn, None).expect("hit");
    assert!((found.local.0 - center.0).abs() < 1e-9 && (found.local.1 - center.1).abs() < 1e-9);

    let rotation = Rotation { degrees: 23.5, cx: 10.0, cy: -4.0 };
    let back = rotation.apply_inverse(rotation.apply((7.0, 9.0)));
    assert!((back.0 - 7.0).abs() < 1e-9 && (back.1 - 9.0).abs() < 1e-9, "{back:?}");
    assert_eq!(rotation.apply((7.0, 9.0)), rotate_point(7.0, 9.0, 23.5, 10.0, -4.0));
}

#[test]
fn hit_test_takes_the_key_drawn_on_top() {
    let keys = layout(r#"[["0,0",{"x":-1},"0,1",{"x":-1},"0,2"]]"#);
    let at = units(0.5, 0.5);
    assert_eq!(hit(&keys, at), Some(2));
    let selected = |col| Some(KeyPosition::Switch(Some(MatrixPos::new(0, col))));
    assert_eq!(hit_test(&keys, 1.0, at, selected(0)).map(|h| h.index), Some(0));
    assert_eq!(hit_test(&keys, 1.0, at, selected(9)).map(|h| h.index), Some(2));
}

#[test]
fn hit_test_takes_an_encoder_as_a_circle() {
    let keys = layout(r#"[["0,0\n\n\n\n\n\n\n\n\ne","0,1\n\n\n\n\n\n\n\n\ne"]]"#);
    assert_eq!(hit(&keys, units(1.45, 0.47)), Some(1));
    assert_eq!(hit(&keys, (3.0, 3.0)), None);
    let selected = Some(KeyPosition::Encoder(Some(EncoderPos::new(0, 1))));
    assert_eq!(hit_test(&keys, 1.0, units(1.45, 0.47), selected).map(|h| h.index), Some(1));
}

#[test]
fn every_key_of_the_recorded_layouts_is_hit_at_its_center() {
    let bounds = fixture("bounds.json");
    let mut tested = 0;
    for set in list(&bounds) {
        let name = text(get(set, "name"));
        if name.starts_with("synthetic") {
            continue;
        }
        let all = keys(get(set, "keys"));
        for case in list(get(set, "cases")) {
            let options = options(get(case, "options"));
            // Without chosen options every alternative is drawn over the others.
            if options.is_empty() && all.iter().any(|key| key.layout_index >= 0.0) {
                continue;
            }
            let visible = visible_keys(&all, &options);
            for (index, key) in visible.iter().enumerate() {
                for scale in [0.5, 1.0] {
                    let center = key_center(key, scale);
                    let found = hit_test(&visible, scale, center, None).expect("a key").index;
                    // A later key in the same place is drawn over this one.
                    assert!(
                        found == index || (found > index && key_center(&visible[found], scale) == center),
                        "{name} {options:?} {key:?}: {found}"
                    );
                    tested += 1;
                }
            }
        }
    }
    assert!(tested > 1000, "{tested}");
}
