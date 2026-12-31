// SPDX-License-Identifier: GPL-2.0-or-later
//! The window's saved size and position, against the table recorded for the
//! app, and the gate on the development tools.

use pipette_js_json::Value;
use pipette_ui::state::window_state::{
    MIN_SIZE, Rect, clamp_bounds_to_work_area, effective_min_size, load_window_state,
};

#[path = "../../src/state/release_gate.rs"]
mod release_gate;

fn table() -> Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/window-bounds.json");
    pipette_js_json::parse(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn cases<'a>(table: &'a Value, name: &str) -> &'a [Value] {
    let Some(Value::Array(cases)) = table.as_object().and_then(|t| t.get(name)) else {
        panic!("no cases {name}");
    };
    assert!(!cases.is_empty(), "no cases {name}");
    cases
}

fn field<'a>(value: &'a Value, name: &str) -> &'a Value {
    value.as_object().and_then(|object| object.get(name)).unwrap_or_else(|| panic!("no {name}"))
}

/// A recorded number: NaN is written as the string "NaN".
fn number(value: &Value, name: &str) -> f64 {
    match field(value, name) {
        Value::Number(n) => *n,
        _ => f64::NAN,
    }
}

fn rect(value: &Value) -> Rect {
    Rect {
        x: number(value, "x"),
        y: number(value, "y"),
        width: number(value, "width"),
        height: number(value, "height"),
    }
}

fn same(a: f64, b: f64) -> bool {
    a == b || (a.is_nan() && b.is_nan())
}

fn same_rect(a: Rect, b: Rect) -> bool {
    same(a.x, b.x) && same(a.y, b.y) && same(a.width, b.width) && same(a.height, b.height)
}

#[test]
fn the_window_geometry_matches_the_recorded_table() {
    let table = table();
    let minimum = field(&table, "minSize");
    assert_eq!((MIN_SIZE.width, MIN_SIZE.height), (number(minimum, "width"), number(minimum, "height")));

    for case in cases(&table, "effectiveMinSize") {
        let area = field(case, "workArea");
        let size = pipette_ui::state::window_state::Size {
            width: number(area, "width"),
            height: number(area, "height"),
        };
        let got = effective_min_size(size, number(case, "minWidth"), number(case, "minHeight"));
        let want = field(case, "result");
        assert!(
            same(got.width, number(want, "width")) && same(got.height, number(want, "height")),
            "{case:?}"
        );
    }
    for case in cases(&table, "clampBoundsToWorkArea") {
        let got = clamp_bounds_to_work_area(rect(field(case, "bounds")), rect(field(case, "workArea")));
        assert!(same_rect(got, rect(field(case, "result"))), "{case:?}");
    }
    for case in cases(&table, "loadWindowState") {
        let stored = match field(case, "stored") {
            Value::String(text) => Some(pipette_js_json::parse(&text.to_string_lossy()).unwrap()),
            _ => None,
        };
        let Value::Array(displays) = field(case, "displays") else { panic!("no displays") };
        let displays: Vec<Rect> = displays.iter().map(rect).collect();
        let got = load_window_state(stored.as_ref(), &displays);
        assert!(same_rect(got, rect(field(case, "result"))), "{case:?}");
    }
}

#[test]
fn a_release_build_cannot_have_the_development_tools() {
    assert!(release_gate::refused_dev_tools(true, "release").is_some());
    assert!(release_gate::refused_dev_tools(true, "debug").is_none());
    assert!(release_gate::refused_dev_tools(false, "release").is_none());
    assert!(release_gate::refused_dev_tools(false, "debug").is_none());
}
