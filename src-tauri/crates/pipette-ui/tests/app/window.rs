// SPDX-License-Identifier: GPL-2.0-or-later
//! The window's saved size and position, against the table recorded for the
//! app, and the gate on the development tools.

use std::time::{Duration, Instant};

use pipette_js_json::Value;
use pipette_ui::state::window_state::{
    Display, MIN_SIZE, NormalWindow, Rect, WindowReadout, clamp_bounds_to_work_area, effective_min_size,
    load_window_state, place_by_system, to_value,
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

/// A display whose work area is all of it.
fn display(x: f64, width: f64, height: f64) -> Display {
    let bounds = Rect { x, y: 0., width, height };
    Display { bounds, work_area: bounds }
}

/// The stored window of `width` and `height` at `x`, opened by a window system
/// that places the windows itself: its size, and its minimum size.
fn opened_by_system(x: f64, width: f64, height: f64, displays: &[Display]) -> ((f64, f64), (f64, f64)) {
    let stored = to_value(Rect { x, y: 19., width, height });
    let placement = place_by_system(Some(&stored), displays);
    assert!(!placement.positioned);
    let (size, min) = (placement.bounds.size(), placement.min_size);
    ((size.width, size.height), (min.width, min.height))
}

#[test]
fn a_window_the_system_places_keeps_its_size_wherever_it_was() {
    let wide = [display(0., 2752., 1152.)];
    // The second position is on a display that is gone.
    for x in [22., 5000.] {
        assert_eq!(opened_by_system(x, 1946., 1109., &wide), ((1946., 1109.), (1280., 1024.)));
    }
}

#[test]
fn a_window_the_system_places_fits_a_display_and_can_be_made_to_fit_all() {
    let both = [display(0., 1440., 900.), display(1440., 2752., 1152.)];
    assert_eq!(opened_by_system(22., 1946., 1109., &both), ((1946., 1109.), (1280., 900.)));
    // A height between the two minimums is the user's.
    assert_eq!(opened_by_system(22., 1500., 950., &both), ((1500., 950.), (1280., 900.)));
    // The wide display has the larger area, the other one the room.
    let wide = [display(0., 3840., 1080.), display(3840., 2560., 1440.)];
    assert_eq!(opened_by_system(22., 1946., 1300., &wide), ((1946., 1300.), (1280., 1024.)));
    assert_eq!(opened_by_system(22., 1946., 1109., &both[..1]), ((1440., 900.), (1280., 900.)));
    assert_eq!(opened_by_system(22., 1946., 1109., &[]), ((1946., 1109.), (1280., 1024.)));
}

#[test]
fn a_window_the_system_places_has_the_default_size_the_first_time() {
    let placement = place_by_system(None, &[display(0., 2752., 1152.)]);
    assert_eq!((placement.bounds.width, placement.bounds.height), (1440., 1024.));
}

/// The height saved for a window that had these heights, each after this many
/// milliseconds, the last flag being whether it filled the screen.
fn normal_height(seen: &[(u64, f64, bool)]) -> f64 {
    let readout = |height| WindowReadout {
        bounds: Rect { x: 0., y: 0., width: 1500., height },
        visible: true,
        minimized: false,
        position_known: true,
    };
    let mut now = Instant::now();
    let mut window = NormalWindow::new(readout(1030.), now);
    for &(after, height, filling) in seen {
        now += Duration::from_millis(after);
        window.see(readout(height), filling, now);
    }
    window.readout().bounds.height
}

#[test]
fn a_window_that_fills_the_screen_keeps_its_own_size() {
    assert_eq!(normal_height(&[(9000, 1100., false)]), 1100.);
    assert_eq!(normal_height(&[(9000, 1100., false), (9000, 1400., true)]), 1100.);
    // Seen again while it fills the screen, then made normal.
    let long = [(9000, 1100., false), (9000, 1400., true), (9000, 1400., true)];
    assert_eq!(normal_height(&long), 1100.);
    assert_eq!(normal_height(&[&long[..], &[(9000, 1100., false), (50, 1060., false)]].concat()), 1060.);
}

#[test]
fn a_size_given_before_the_window_is_said_to_be_maximized_is_not_its_own() {
    let at_once = [(9000, 1100., false), (9000, 1400., false), (20, 1400., true)];
    assert_eq!(normal_height(&at_once), 1100.);
    let in_steps = [(9000, 1200., false), (16, 1300., false), (16, 1400., true), (9000, 1400., true)];
    assert_eq!(normal_height(&in_steps), 1030.);
    // Maximized as it opens.
    assert_eq!(normal_height(&[(5, 1400., true)]), 1030.);
}

#[test]
fn a_release_build_cannot_have_the_development_tools() {
    assert!(release_gate::refused_dev_tools(true, "release").is_some());
    assert!(release_gate::refused_dev_tools(true, "debug").is_none());
    assert!(release_gate::refused_dev_tools(false, "release").is_none());
    assert!(release_gate::refused_dev_tools(false, "debug").is_none());
}
