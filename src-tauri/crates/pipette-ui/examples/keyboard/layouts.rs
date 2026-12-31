// SPDX-License-Identifier: GPL-2.0-or-later
//! The boards of the example, with the legends their keycodes give.

use std::collections::HashMap;
use std::sync::Arc;

use pipette_keycodes::{KeyboardContext, KeycodeTable};
use pipette_layout::{KleKey, filter_visible_keys, parse_kle};
use pipette_ui::keyboard::{KeyLegend, KeyboardProps, Slot};

/// The virtual keyboard's first layer, row-major, 5 rows of 14.
const FIRST_LAYER: [u16; 70] = [
    0x0029, 0x001e, 0x001f, 0x0020, 0x0021, 0x0022, 0x0023, 0x0024, 0x0025, 0x0026, 0x0027, 0x002d, 0x002e,
    0x002a, 0x002b, 0x0014, 0x001a, 0x0008, 0x0015, 0x0017, 0x001c, 0x0018, 0x000c, 0x0012, 0x0013, 0x002f,
    0x0030, 0x0031, 0x00e0, 0x0004, 0x0016, 0x0007, 0x0009, 0x000a, 0x000b, 0x000d, 0x000e, 0x000f, 0x0033,
    0x0034, 0x0028, 0x0000, 0x00e1, 0x001d, 0x001b, 0x0006, 0x0019, 0x0005, 0x0011, 0x0010, 0x0036, 0x0037,
    0x0038, 0x00e5, 0x0000, 0x0000, 0x012c, 0x00e3, 0x00e2, 0x0000, 0x412c, 0x0000, 0x412a, 0x00e6, 0x00e7,
    0x0065, 0x5221, 0x004c, 0x0000, 0x0000,
];

const VIRTUAL_DEFINITION: &str = include_str!("../../../../../e2e-tauri/fixtures/gpk60-63r-definition.json");

pub const ISO: &str = r#"[
  ["0,0", "0,1", "0,2", "0,3", "0,4", "0,5", "0,6", "0,7", "0,8", "0,9", "0,10", "0,11", "0,12", {"w": 2}, "0,13"],
  [{"w": 1.5}, "1,0", "1,1", "1,2", "1,3", "1,4", "1,5", "1,6", "1,7", "1,8", "1,9", "1,10", "1,11", "1,12",
   {"x": 0.25, "w": 1.25, "h": 2, "w2": 1.5, "h2": 1, "x2": -0.25}, "2,13"],
  [{"w": 1.25, "w2": 1.75, "l": true}, "2,0", {"x": 0.5}, "2,1", "2,2", "2,3", "2,4", "2,5", "2,6", "2,7",
   "2,8", "2,9", "2,10", "2,11", "2,12"],
  [{"w": 1.25}, "3,0", "3,1", "3,2", "3,3", "3,4", "3,5", "3,6", "3,7", "3,8", "3,9", "3,10", "3,11",
   {"w": 2.75}, "3,12"]
]"#;

const SPLIT: &str = r#"[
  [{"x": 0.5}, "0,0", "0,1", "0,2", "0,3", "0,4", {"x": 3.5}, "0,5", "0,6", "0,7", "0,8", "0,9"],
  [{"x": 0.25}, "1,0", "1,1", "1,2", "1,3", "1,4", {"x": 4}, "1,5", "1,6", "1,7", "1,8", "1,9"],
  ["2,0", "2,1", "2,2", "2,3", "2,4", {"x": 4.5}, "2,5", "2,6", "2,7", "2,8", "2,9"],
  [{"r": 15, "rx": 3.5, "ry": 3.4, "x": 0}, "3,0", "3,1", {"h": 1.5}, "3,2"],
  [{"r": 30, "rx": 5.6, "ry": 3.8, "x": 0.4}, "3,3", {"w": 1.5}, "3,4"],
  [{"r": -30, "rx": 9.4, "ry": 3.8, "x": -2.9}, {"w": 1.5}, "3,5", "3,6"],
  [{"r": -15, "rx": 11.5, "ry": 3.4, "x": -3}, {"h": 1.5}, "3,7", "3,8", "3,9"]
]"#;

const ENCODERS: &str = r#"[
  ["0,0\n\n\n\n\n\n\n\n\ne", "0,1\n\n\n\n\n\n\n\n\ne", {"x": 0.5}, "0,0", "0,1", "0,2", {"x": 0.5},
   "1,0\n\n\n\n\n\n\n\n\ne", "1,1\n\n\n\n\n\n\n\n\ne"],
  [{"x": 2.5}, "1,0", "1,1", "1,2"],
  [{"x": 2.5}, "2,0", "2,1", "2,2"],
  [{"r": 20, "rx": 6, "ry": 1.2, "x": 0.5}, "2,0\n\n\n\n\n\n\n\n\ne", "2,1\n\n\n\n\n\n\n\n\ne"]
]"#;

fn parse(kle: &str) -> Arc<[KleKey]> {
    let value = pipette_js_json::parse(kle).expect("JSON");
    let pipette_js_json::Value::Array(rows) = value else { panic!("KLE rows") };
    parse_kle(&rows).expect("KLE").keys.into()
}

pub fn table() -> KeycodeTable {
    let keyboard = KeyboardContext { layers: 4, tap_dance_count: 4, macro_count: 4, ..Default::default() };
    KeycodeTable::for_keyboard(&keyboard).expect("the keycodes of a small keyboard")
}

/// Legends for the keys of a board, taking the keycodes in turn.
fn legends(keys: &[KleKey], table: &KeycodeTable, codes: &[&str]) -> HashMap<Slot, KeyLegend> {
    keys.iter()
        .filter_map(Slot::of)
        .zip(codes.iter().cycle())
        .map(|(slot, code)| {
            let legend = match slot {
                Slot::Key(_) => KeyLegend::key(table, code, None, None),
                Slot::Encoder(_) => KeyLegend::encoder(table, code),
            };
            (slot, legend)
        })
        .collect()
}

fn board(keys: Arc<[KleKey]>, codes: &[&str]) -> KeyboardProps {
    let legends = Arc::new(legends(&keys, &table(), codes));
    let mut props = KeyboardProps { keys, legends, ..KeyboardProps::default() };
    props.options.label = "Keymap".into();
    props
}

/// The virtual keyboard's layout with its first layer.
pub fn virtual_keyboard() -> KeyboardProps {
    let definition = pipette_layout::KeyboardDefinition::from_json(VIRTUAL_DEFINITION).expect("JSON");
    let Some(pipette_js_json::Value::Array(rows)) = definition.keymap() else { panic!("a keymap") };
    let layout = parse_kle(rows).expect("KLE");
    let keys: Arc<[KleKey]> = filter_visible_keys(&layout.keys, &Default::default()).into();
    let table = table();
    let legends: HashMap<Slot, KeyLegend> = keys
        .iter()
        .filter_map(|key| {
            let pos = key.matrix_pos()?;
            let code = FIRST_LAYER[(pos.row * 14 + pos.col) as usize];
            Some((Slot::Key(pos), KeyLegend::key(&table, &table.serialize(code), None, None)))
        })
        .collect();
    let mut props = KeyboardProps { keys, legends: Arc::new(legends), ..KeyboardProps::default() };
    props.options.drag_swap = true;
    props.options.label = "Keymap".into();
    props
}

pub fn iso() -> KeyboardProps {
    board(
        parse(ISO),
        &["KC_ESCAPE", "KC_1", "KC_2", "KC_Q", "KC_W", "LSFT_T(KC_A)", "KC_ENTER", "KC_NONUS_HASH"],
    )
}

pub fn split() -> KeyboardProps {
    board(
        parse(SPLIT),
        &["KC_Q", "KC_W", "KC_1", "LT1(KC_SPACE)", "MO(1)", "KC_HENK", "LCTL_T(KC_BSPACE)", "KC_INT3"],
    )
}

pub fn encoders() -> KeyboardProps {
    board(
        parse(ENCODERS),
        &["KC_VOLU", "KC_VOLD", "KC_A", "KC_1", "LT1(KC_A)", "KC_MPLY", "LSFT(KC_8)", "KC_PGDOWN"],
    )
}

/// `count` keys in rows of 15, every fourth a tap/hold key, every legend
/// different, all turned by `rotation` degrees.
pub fn many(count: usize, rotation: f64) -> KeyboardProps {
    let keys: Arc<[KleKey]> = (0..count)
        .map(|i| {
            let (row, col) = ((i / 15) as u32, (i % 15) as u32);
            KleKey {
                x: f64::from(col),
                y: f64::from(row),
                rotation,
                rotation_x: 7.5,
                rotation_y: f64::from(count as u32 / 30),
                position: pipette_layout::KeyPosition::Switch(Some(pipette_layout::MatrixPos::new(row, col))),
                ..KleKey::default()
            }
        })
        .collect();
    let legends: HashMap<Slot, KeyLegend> = keys
        .iter()
        .filter_map(Slot::of)
        .enumerate()
        .map(|(i, slot)| {
            let legend = match i % 4 {
                1 => KeyLegend::plain(format!("!{i}\n{i}")),
                3 => KeyLegend {
                    outer: format!("LT {i}").into(),
                    inner: format!("Sp{i}").into(),
                    masked: true,
                },
                _ => KeyLegend::plain(format!("K{i}")),
            };
            (slot, legend)
        })
        .collect();
    let mut props = KeyboardProps { keys, legends: Arc::new(legends), ..KeyboardProps::default() };
    props.options.label = "Keymap".into();
    props
}

/// A split board of 60 keys with both halves turned, a fifth of them tap/hold
/// keys. Every layer's legends are different, with some Japanese ones.
pub fn turned_split(layer: usize) -> KeyboardProps {
    let keys: Arc<[KleKey]> = (0..60)
        .map(|i| {
            let (row, col) = (i / 12, i % 12);
            let left = col < 6;
            KleKey {
                x: f64::from(col) + if left { 0. } else { 2. },
                y: f64::from(row),
                rotation: if left { 12. } else { -12. },
                rotation_x: if left { 3. } else { 11. },
                rotation_y: 2.5,
                position: pipette_layout::KeyPosition::Switch(Some(pipette_layout::MatrixPos::new(row, col))),
                ..KleKey::default()
            }
        })
        .collect();
    let legends: HashMap<Slot, KeyLegend> = keys
        .iter()
        .filter_map(Slot::of)
        .enumerate()
        .map(|(i, slot)| {
            let legend = match i % 5 {
                1 => KeyLegend::plain(format!("!{layer}\n{i}")),
                3 => KeyLegend {
                    outer: format!("LT {layer}").into(),
                    inner: format!("Sp{i}").into(),
                    masked: true,
                },
                4 => KeyLegend::plain(format!("変換{}", layer * 60 + i)),
                _ => KeyLegend::plain(format!("K{}", layer * 60 + i)),
            };
            (slot, legend)
        })
        .collect();
    let mut props = KeyboardProps { keys, legends: Arc::new(legends), ..KeyboardProps::default() };
    props.options.label = "Keymap".into();
    props
}
