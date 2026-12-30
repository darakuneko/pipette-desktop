// SPDX-License-Identifier: GPL-2.0-or-later
//! What broken or hostile data can cost: key counts, geometry and the matrix
//! size are bounded, and large layouts are handled in linear time.
//!
//! The time bounds are several times what a debug build needs and far below
//! what the unbounded or quadratic work would take.

use std::time::{Duration, Instant};

use pipette_js_json::Value;
use pipette_layout::ergonomics::{FingerType, build_ergonomics_context};
use pipette_layout::ergonomics::{build_ergonomics_by_pos, estimate_ergonomics_with_context};
use pipette_layout::matrix_state::parse_matrix_state;
use pipette_layout::{KeyPosition, KleError, KleKey, MAX_GEOMETRY, MAX_KEYS, MatrixPos, parse_kle};

fn parse(json: &str) -> Result<usize, KleError> {
    let Value::Array(rows) = pipette_js_json::parse(json).expect("json") else {
        panic!("not rows: {json}");
    };
    parse_kle(&rows).map(|layout| layout.keys.len())
}

fn row_of(keys: usize) -> String {
    format!("[{}]", vec![r#""0,0""#; keys].join(","))
}

#[test]
fn key_count_is_limited() {
    assert_eq!(parse(&format!("[{}]", row_of(MAX_KEYS))), Ok(MAX_KEYS));
    assert_eq!(parse(&format!("[{}]", row_of(MAX_KEYS + 1))), Err(KleError::TooManyKeys));
    // Counted over the rows, not per row.
    let half = row_of(MAX_KEYS / 2);
    assert_eq!(parse(&format!("[{half},{half},{}]", row_of(1))), Err(KleError::TooManyKeys));
}

#[test]
fn geometry_is_limited() {
    let one = |props: &str| parse(&format!(r#"[[{props},"0,0"]]"#));
    for name in ["x", "y", "w", "h", "x2", "y2", "w2", "h2", "r", "rx", "ry"] {
        assert_eq!(one(&format!(r#"{{"{name}":{MAX_GEOMETRY}}}"#)), Ok(1), "{name}");
        for bad in ["10001", "-10001", "1e400", "-1e400", r#""wide""#] {
            assert_eq!(
                one(&format!(r#"{{"{name}":{bad}}}"#)),
                Err(KleError::GeometryOutOfRange),
                "{name} {bad}"
            );
        }
    }
    // Positions that only add up past the limit.
    assert_eq!(parse(r#"[[{"x":6000},"0,0",{"x":6000},"0,1"]]"#), Err(KleError::GeometryOutOfRange));
}

#[test]
fn a_huge_text_size_list_costs_no_more_per_key() {
    let sizes = vec!["5"; 200_000].join(",");
    let keys = vec![r#""a""#; MAX_KEYS].join(",");
    let json = format!(r#"[[{{"fa":[{sizes}]}},{keys}]]"#);
    let start = Instant::now();
    assert_eq!(parse(&json), Ok(MAX_KEYS));
    assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
}

/// The TypeScript's loop, visiting every switch of the matrix.
fn every_switch(data: &[u8], rows: u32, cols: u32) -> Vec<MatrixPos> {
    let row_size = cols.div_ceil(8) as usize;
    let mut pressed = Vec::new();
    for row in 0..rows {
        for col in 0..cols {
            let index = row as usize * row_size + (row_size - 1 - col as usize / 8);
            if data.get(index).is_some_and(|byte| byte >> (col % 8) & 1 == 1) {
                pressed.push(MatrixPos::new(row, col));
            }
        }
    }
    pressed
}

#[test]
fn matrix_state_stops_at_the_end_of_the_data() {
    let data: Vec<u8> = (0..40u32).map(|i| (i * 73 + 41) as u8).collect();
    for rows in 0..12 {
        for cols in 0..40 {
            for length in 0..data.len() {
                let pressed: Vec<MatrixPos> =
                    parse_matrix_state(&data[..length], rows, cols).into_iter().collect();
                assert_eq!(pressed, every_switch(&data[..length], rows, cols), "{rows}x{cols}");
            }
        }
    }

    let start = Instant::now();
    assert!(parse_matrix_state(&data, u32::MAX, 0).is_empty());
    // The one row the data reaches has only its highest columns in it.
    let pressed = parse_matrix_state(&data, u32::MAX, u32::MAX);
    assert!(pressed.iter().all(|pos| pos.row == 0));
    assert!(parse_matrix_state(&data, u32::MAX, 8).len() <= data.len() * 8);
    assert!(start.elapsed() < Duration::from_secs(5), "{:?}", start.elapsed());
}

/// A row of `count` keys over a row of two thumb keys.
fn wide_layout(count: u32) -> Vec<KleKey> {
    let key = |row, col, x| KleKey {
        x,
        y: f64::from(row),
        position: KeyPosition::Switch(Some(MatrixPos::new(row, col))),
        ..KleKey::default()
    };
    let mut keys: Vec<KleKey> = (0..count).map(|col| key(0, col, f64::from(col))).collect();
    keys.extend([key(1, 0, 0.0), key(1, 1, f64::from(count))]);
    keys
}

#[test]
fn ergonomics_of_a_large_layout_take_linear_time() {
    let keys = wide_layout(100_000);
    let start = Instant::now();
    let by_pos = build_ergonomics_by_pos(&keys);
    assert!(start.elapsed() < Duration::from_secs(30), "{:?}", start.elapsed());
    assert_eq!(by_pos.len(), keys.len());
    assert_eq!(by_pos[&MatrixPos::new(0, 0)].finger, Some(FingerType::LeftPinky));
    assert_eq!(by_pos[&MatrixPos::new(1, 1)].finger, Some(FingerType::RightThumb));
}

#[test]
fn ergonomics_of_all_keys_match_the_estimate_of_each() {
    // Repeated switches, keys without one, and an encoder.
    let mut keys = wide_layout(40);
    keys.extend(wide_layout(7).into_iter().map(|key| KleKey { y: key.y + 2.0, ..key }));
    keys[3].position = KeyPosition::Switch(None);
    keys[5].position = KeyPosition::Encoder(None);
    let ctx = build_ergonomics_context(&keys).expect("context");
    let by_pos = build_ergonomics_by_pos(&keys);
    for (pos, meta) in &by_pos {
        let last = keys.iter().rev().find(|key| match key.position {
            KeyPosition::Switch(switch) => switch == Some(*pos),
            KeyPosition::Encoder(_) => *pos == MatrixPos::new(0, 0),
        });
        let expected = estimate_ergonomics_with_context(last.expect("key"), &ctx);
        assert_eq!(*meta, expected, "{pos:?}");
    }
}
