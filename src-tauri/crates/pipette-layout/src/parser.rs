// SPDX-License-Identifier: GPL-2.0-or-later
// KLE (Keyboard Layout Editor) parser, after vial-gui's kle_serial.py and
// https://github.com/ijprest/kle-serial

use pipette_js_json::{Object, Value, js_string};

use crate::js;
use crate::types::{EncoderPos, KeyPosition, KeyboardLayout, KleKey, MatrixPos};

/// Why KLE data cannot be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum KleError {
    #[error("Rotation can only be specified on the first key in a row")]
    RotationNotFirst,
    /// A label under an `a` value that is not one of 0 to 7.
    #[error("Unknown label alignment")]
    UnknownAlignment,
    /// A `t` value that is not a string.
    #[error("Text color is not a string")]
    TextColorNotString,
    #[error("Keymap is not a list of rows")]
    RowsNotIterable,
    /// More than [`MAX_KEYS`] keys.
    #[error("Too many keys")]
    TooManyKeys,
    /// A position, size or rotation that is not finite or is larger than
    /// [`MAX_GEOMETRY`] either way.
    #[error("Key position, size or rotation out of range")]
    GeometryOutOfRange,
}

/// The most keys a layout may have. The largest real boards have under 300.
pub const MAX_KEYS: usize = 4096;

/// The largest magnitude of a key's positions and sizes (in key units) and of
/// its rotation (in degrees), far past any real board.
pub const MAX_GEOMETRY: f64 = 10_000.0;

fn check_geometry(key: &KleKey) -> Result<(), KleError> {
    let values = [
        key.x,
        key.y,
        key.width,
        key.height,
        key.x2,
        key.y2,
        key.width2,
        key.height2,
        key.rotation,
        key.rotation_x,
        key.rotation_y,
    ];
    // NaN fails the comparison.
    if values.iter().all(|value| value.abs() <= MAX_GEOMETRY) {
        Ok(())
    } else {
        Err(KleError::GeometryOutOfRange)
    }
}

/// Label positions per alignment flag (`a` = 0..7): `LABEL_MAP[a][i]` is the
/// canonical position of the i-th label, -1 when it has none.
const LABEL_MAP: [[i8; 12]; 8] = [
    [0, 6, 2, 8, 9, 11, 3, 5, 1, 4, 7, 10],          // 0 = no centering
    [1, 7, -1, -1, 9, 11, 4, -1, -1, -1, -1, 10],    // 1 = center x
    [3, -1, 5, -1, 9, 11, -1, -1, 4, -1, -1, 10],    // 2 = center y
    [4, -1, -1, -1, 9, 11, -1, -1, -1, -1, -1, 10],  // 3 = center x & y
    [0, 6, 2, 8, 10, -1, 3, 5, 1, 4, 7, -1],         // 4 = center front (default)
    [1, 7, -1, -1, 10, -1, 4, -1, -1, -1, -1, -1],   // 5 = center front & x
    [3, -1, 5, -1, 10, -1, -1, -1, 4, -1, -1, -1],   // 6 = center front & y
    [4, -1, -1, -1, 10, -1, -1, -1, -1, -1, -1, -1], // 7 = center front & x & y
];

/// Moves the present labels, given in input order, to their canonical
/// positions. `align` is `None` for an unknown alignment flag, which is an
/// error only once there is a label to place.
fn reorder_labels<T: Clone>(labels: &[Option<T>], align: Option<usize>) -> Result<[Option<T>; 12], KleError> {
    let mut ret: [Option<T>; 12] = std::array::from_fn(|_| None);
    for (i, label) in labels.iter().enumerate() {
        let Some(label) = label else { continue };
        let mapping = align.and_then(|a| LABEL_MAP.get(a)).ok_or(KleError::UnknownAlignment)?;
        if let Some(pos) = mapping.get(i).and_then(|&p| usize::try_from(p).ok()) {
            ret[pos] = Some(label.clone());
        }
    }
    Ok(ret)
}

/// The non-empty parts of `text` split at newlines; `None` for an empty one.
fn split_lines(text: &str) -> Vec<Option<String>> {
    text.split('\n').map(|part| (!part.is_empty()).then(|| part.to_owned())).collect()
}

/// A text size entry: `None` for null and the empty string.
fn text_size_entry(value: &Value) -> Option<f64> {
    match value {
        Value::Null => None,
        Value::String(s) if s.is_empty() => None,
        other => Some(js::to_number(other)),
    }
}

fn number(props: &Object, key: &str) -> Option<f64> {
    props.get(key).map(js::to_number)
}

fn flag(props: &Object, key: &str) -> Option<bool> {
    props.get(key).map(Value::is_truthy)
}

/// The state carried from key to key.
struct State {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    x2: f64,
    y2: f64,
    width2: f64,
    height2: f64,
    rotation: f64,
    rotation_x: f64,
    rotation_y: f64,
    color: String,
    nub: bool,
    stepped: bool,
    decal: bool,
    ghost: bool,
    text_color: [Option<String>; 12],
    text_size: Vec<Option<f64>>,
    /// Origin of the current rotation cluster.
    cluster_x: f64,
    cluster_y: f64,
    align: Option<usize>,
    default_text_color: String,
    default_text_size: Option<f64>,
}

impl State {
    fn new() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 1.0,
            x2: 0.0,
            y2: 0.0,
            width2: 0.0,
            height2: 0.0,
            rotation: 0.0,
            rotation_x: 0.0,
            rotation_y: 0.0,
            color: "#cccccc".to_owned(),
            nub: false,
            stepped: false,
            decal: false,
            ghost: false,
            text_color: Default::default(),
            text_size: Vec::new(),
            cluster_x: 0.0,
            cluster_y: 0.0,
            align: Some(4),
            default_text_color: "#000000".to_owned(),
            default_text_size: Some(3.0),
        }
    }

    /// Builds the key of a label string and moves past it.
    fn key(&mut self, text: &str) -> Result<KleKey, KleError> {
        let labels = reorder_labels(&split_lines(text), self.align)?;
        let mut text_size = reorder_labels(&self.text_size, self.align)?;
        let mut text_color = self.text_color.clone();
        for i in 0..12 {
            if labels[i].is_none() {
                text_size[i] = None;
                text_color[i] = None;
            }
            if text_size[i].is_some() && text_size[i] == self.default_text_size {
                text_size[i] = None;
            }
            if text_color[i].as_deref() == Some(self.default_text_color.as_str()) {
                text_color[i] = None;
            }
        }

        let mut key = KleKey {
            x: self.x,
            y: self.y,
            width: self.width,
            height: self.height,
            x2: self.x2,
            y2: self.y2,
            width2: if self.width2 == 0.0 { self.width } else { self.width2 },
            height2: if self.height2 == 0.0 { self.height } else { self.height2 },
            rotation: self.rotation,
            rotation_x: self.rotation_x,
            rotation_y: self.rotation_y,
            color: self.color.clone(),
            labels,
            text_color,
            text_size,
            decal: self.decal,
            nub: self.nub,
            stepped: self.stepped,
            ghost: self.ghost,
            ..KleKey::default()
        };
        parse_key_labels(&mut key);

        self.x += self.width;
        self.width = 1.0;
        self.height = 1.0;
        self.x2 = 0.0;
        self.y2 = 0.0;
        self.width2 = 0.0;
        self.height2 = 0.0;
        self.nub = false;
        self.stepped = false;
        self.decal = false;
        Ok(key)
    }

    /// Applies a property object.
    fn apply(&mut self, props: &Object) -> Result<(), KleError> {
        if let Some(r) = number(props, "r") {
            self.rotation = r;
        }
        if let Some(rx) = number(props, "rx") {
            self.rotation_x = rx;
            self.cluster_x = rx;
            self.x = self.cluster_x;
            self.y = self.cluster_y;
        }
        if let Some(ry) = number(props, "ry") {
            self.rotation_y = ry;
            self.cluster_y = ry;
            self.x = self.cluster_x;
            self.y = self.cluster_y;
        }
        if let Some(a) = props.get("a") {
            let name = js_string(Some(a));
            self.align = (0..LABEL_MAP.len()).find(|i| i.to_string() == name);
        }
        if let Some(f) = props.get("f") {
            self.default_text_size = text_size_entry(f);
            self.text_size = Vec::new();
        }
        if let Some(f2) = props.get("f2") {
            if self.text_size.len() < 12 {
                self.text_size.resize(12, None);
            }
            let f2 = text_size_entry(f2);
            self.text_size[1..12].fill(f2);
        }
        if let Some(fa) = props.get("fa") {
            self.text_size = match fa {
                // Only the first 12 entries have a label position; every key
                // reads the list again.
                Value::Array(items) => items.iter().take(12).map(text_size_entry).collect(),
                _ => Vec::new(),
            };
        }
        if let Some(c) = props.get("c") {
            self.color = js_string(Some(c));
        }
        if let Some(t) = props.get("t") {
            let Value::String(t) = t else {
                return Err(KleError::TextColorNotString);
            };
            let t = t.to_string_lossy();
            if let Some(first) = t.split('\n').next().filter(|first| !first.is_empty()) {
                self.default_text_color = first.to_owned();
            }
            self.text_color = reorder_labels(&split_lines(&t), self.align)?;
        }
        if let Some(x) = number(props, "x") {
            self.x += x;
        }
        if let Some(y) = number(props, "y") {
            self.y += y;
        }
        if let Some(w) = number(props, "w") {
            self.width = w;
            self.width2 = w;
        }
        if let Some(h) = number(props, "h") {
            self.height = h;
            self.height2 = h;
        }
        if let Some(x2) = number(props, "x2") {
            self.x2 = x2;
        }
        if let Some(y2) = number(props, "y2") {
            self.y2 = y2;
        }
        if let Some(w2) = number(props, "w2") {
            self.width2 = w2;
        }
        if let Some(h2) = number(props, "h2") {
            self.height2 = h2;
        }
        if let Some(n) = flag(props, "n") {
            self.nub = n;
        }
        if let Some(l) = flag(props, "l") {
            self.stepped = l;
        }
        if let Some(d) = flag(props, "d") {
            self.decal = d;
        }
        if flag(props, "g") == Some(true) {
            self.ghost = true;
        }
        Ok(())
    }
}

/// Parses KLE JSON rows. Rows that are not arrays are skipped. More than
/// [`MAX_KEYS`] keys or geometry past [`MAX_GEOMETRY`] is an error.
pub fn parse_kle(rows: &[Value]) -> Result<KeyboardLayout, KleError> {
    let mut keys = Vec::new();
    let mut state = State::new();

    for row in rows {
        let Value::Array(row) = row else { continue };
        for (k, item) in row.iter().enumerate() {
            match item {
                Value::String(text) => {
                    if keys.len() == MAX_KEYS {
                        return Err(KleError::TooManyKeys);
                    }
                    let key = state.key(&text.to_string_lossy())?;
                    check_geometry(&key)?;
                    keys.push(key);
                }
                Value::Object(props) => {
                    if k != 0 && ["r", "rx", "ry"].iter().any(|name| props.contains_key(name)) {
                        return Err(KleError::RotationNotFirst);
                    }
                    state.apply(props)?;
                }
                _ => {}
            }
        }
        state.y += 1.0;
        state.x = state.rotation_x;
    }

    Ok(KeyboardLayout { keys })
}

/// The two numbers of an "a,b" label; `None` without a comma.
fn number_pair(label: Option<&str>) -> Option<(f64, f64)> {
    let mut parts = label?.split(',');
    let first = parts.next()?;
    let second = parts.next()?;
    Some((js::parse_int(first), js::parse_int(second)))
}

/// A parsed number as an index; `None` for NaN, a negative one or one past
/// `u32`.
fn index(number: f64) -> Option<u32> {
    (number >= 0.0 && number <= f64::from(u32::MAX)).then_some(number as u32)
}

/// The position the labels name. A key that is not marked as an encoder and
/// has no "row,col" label is at (0, 0).
fn key_position(labels: &[Option<String>; 12]) -> KeyPosition {
    let pair = number_pair(labels[0].as_deref());
    // Vial's encoder key is marked "e"; its first label is "index,direction".
    if labels[4].as_deref() == Some("e") {
        return match pair {
            Some((idx, dir)) if idx >= 0.0 => {
                let direction = index(dir).and_then(|dir| u8::try_from(dir).ok());
                KeyPosition::Encoder(
                    index(idx)
                        .zip(direction.filter(|&direction| direction <= 1))
                        .map(|(idx, direction)| EncoderPos::new(idx, direction)),
                )
            }
            _ => KeyPosition::Switch(None),
        };
    }
    KeyPosition::Switch(match pair {
        Some((row, col)) => index(row).zip(index(col)).map(|(r, c)| MatrixPos::new(r, c)),
        None => Some(MatrixPos::new(0, 0)),
    })
}

/// Reads the position and layout option out of the labels.
fn parse_key_labels(key: &mut KleKey) {
    key.position = key_position(&key.labels);

    // The bottom-right label is "layout index,layout option".
    if let Some((index, option)) = number_pair(key.labels[8].as_deref()) {
        key.layout_index = index;
        key.layout_option = option;
    }
}
