// SPDX-License-Identifier: GPL-2.0-or-later
//! Keymap snapshots: reading the stored JSON, building one from a keyboard,
//! and naming its keycodes from its own recorded strings rather than the
//! connected keyboard's numbers.

use std::collections::HashMap;

use pipette_js_json::{Object, Value};
use pipette_keycodes::KeycodeTable;
use pipette_layout::{EncoderPos, KeyPosition, KeyboardLayout, KleKey, MatrixPos, pos_key};

/// The most layers of a keyboard: the layer keycodes reach no further.
pub const MAX_SNAPSHOT_LAYERS: usize = 32;

/// The most rows or columns of a matrix.
const MAX_MATRIX_SIDE: usize = 256;

/// `EMPTY_UID`: no keyboard.
const EMPTY_UID: &str = "0x0";

/// The keys of a snapshot's layout.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SnapshotLayout {
    pub keys: Vec<KleKey>,
    /// The recorded `row` and `col` of each key, which name its cell in the
    /// keymap (0, 0 for an encoder).
    pub cells: Vec<(f64, f64)>,
}

impl SnapshotLayout {
    pub fn from_layout(layout: &KeyboardLayout) -> Self {
        let cells = layout
            .keys
            .iter()
            .map(|key| key.matrix_pos().map_or((0.0, 0.0), |p| (f64::from(p.row), f64::from(p.col))))
            .collect();
        Self { keys: layout.keys.clone(), cells }
    }

    /// The `"row,col"` of every key that is drawn (no decal or ghost key).
    pub fn positions(&self) -> Vec<String> {
        self.keys
            .iter()
            .zip(&self.cells)
            .filter(|(key, _)| !key.decal && !key.ghost)
            .map(|(_, &(row, col))| pos_key(row, col))
            .collect()
    }
}

/// `TypingKeymapSnapshot`: the keymap and layout at the start of a record
/// session.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KeymapSnapshot {
    pub uid: String,
    pub product_name: String,
    pub saved_at: f64,
    pub layers: usize,
    pub rows: usize,
    pub cols: usize,
    /// Serialized keycodes by layer, row and column.
    pub keymap: Vec<Vec<Vec<String>>>,
    pub layout: Option<SnapshotLayout>,
    pub vial_protocol: Option<i32>,
}

fn list(value: Option<&Value>) -> &[Value] {
    match value {
        Some(Value::Array(items)) => items,
        _ => &[],
    }
}

fn number(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::Number(n)) => Some(*n),
        _ => None,
    }
}

fn text(value: Option<&Value>) -> Option<String> {
    value.and_then(Value::as_str).map(str::to_owned)
}

fn count(value: Option<&Value>) -> usize {
    number(value).map_or(0, |n| n as usize)
}

fn texts<const N: usize>(value: Option<&Value>) -> [Option<String>; N] {
    let items = list(value);
    std::array::from_fn(|i| text(items.get(i)))
}

fn key_from_value(value: &Value) -> (KleKey, (f64, f64)) {
    let empty = Object::new();
    let o = value.as_object().unwrap_or(&empty);
    let n = |key: &str, default: f64| number(o.get(key)).unwrap_or(default);
    let flag = |key: &str| o.get(key).is_some_and(Value::is_truthy);
    let labels: [Option<String>; 12] = texts(o.get("labels"));
    let index = |x: f64| (x >= 0.0 && x <= f64::from(u32::MAX) && x.fract() == 0.0).then_some(x as u32);
    let (row, col) = (n("row", 0.0), n("col", 0.0));
    let (encoder, direction) = (n("encoderIdx", -1.0), n("encoderDir", -1.0));
    let position = if encoder >= 0.0 {
        let direction = (direction == 0.0 || direction == 1.0).then_some(direction as u8);
        KeyPosition::Encoder(index(encoder).zip(direction).map(|(i, d)| EncoderPos::new(i, d)))
    } else {
        let marked = labels[4].as_deref() == Some("e");
        let pos = index(row).zip(index(col)).map(|(r, c)| MatrixPos::new(r, c));
        KeyPosition::Switch(pos.filter(|_| !marked))
    };
    let sizes = list(o.get("textSize"));
    let base = KleKey::default();
    let key = KleKey {
        x: n("x", base.x),
        y: n("y", base.y),
        width: n("width", base.width),
        height: n("height", base.height),
        x2: n("x2", base.x2),
        y2: n("y2", base.y2),
        width2: n("width2", base.width2),
        height2: n("height2", base.height2),
        rotation: n("rotation", 0.0),
        rotation_x: n("rotationX", 0.0),
        rotation_y: n("rotationY", 0.0),
        color: text(o.get("color")).unwrap_or(base.color),
        labels,
        text_color: texts(o.get("textColor")),
        text_size: std::array::from_fn(|i| number(sizes.get(i))),
        position,
        layout_index: n("layoutIndex", -1.0),
        layout_option: n("layoutOption", -1.0),
        decal: flag("decal"),
        nub: flag("nub"),
        stepped: flag("stepped"),
        ghost: flag("ghost"),
    };
    (key, (row, col))
}

/// A `KleKey` with the properties and order the web app stores.
fn key_to_value(key: &KleKey) -> Value {
    let (row, col) = key.matrix_pos().map_or((0.0, 0.0), |p| (f64::from(p.row), f64::from(p.col)));
    let (index, direction) =
        key.encoder_pos().map_or((-1.0, -1.0), |e| (f64::from(e.index), f64::from(e.direction)));
    let strings = |items: &[Option<String>]| {
        Value::Array(items.iter().map(|v| v.as_deref().map_or(Value::Null, Value::from)).collect())
    };
    let n = Value::Number;
    let fields = [
        ("x", n(key.x)),
        ("y", n(key.y)),
        ("width", n(key.width)),
        ("height", n(key.height)),
        ("x2", n(key.x2)),
        ("y2", n(key.y2)),
        ("width2", n(key.width2)),
        ("height2", n(key.height2)),
        ("rotation", n(key.rotation)),
        ("rotationX", n(key.rotation_x)),
        ("rotationY", n(key.rotation_y)),
        ("color", Value::from(key.color.as_str())),
        ("labels", strings(&key.labels)),
        ("textColor", strings(&key.text_color)),
        ("textSize", Value::Array(key.text_size.iter().map(|v| v.map_or(Value::Null, n)).collect())),
        ("row", n(row)),
        ("col", n(col)),
        ("encoderIdx", n(index)),
        ("encoderDir", n(direction)),
        ("layoutIndex", n(key.layout_index)),
        ("layoutOption", n(key.layout_option)),
        ("decal", Value::Bool(key.decal)),
        ("nub", Value::Bool(key.nub)),
        ("stepped", Value::Bool(key.stepped)),
        ("ghost", Value::Bool(key.ghost)),
    ];
    let mut out = Object::with_capacity(fields.len());
    for (name, value) in fields {
        out.insert(name, value);
    }
    out.into()
}

impl KeymapSnapshot {
    /// A stored snapshot; `None` for a value that is not an object. The
    /// layers are capped at [`MAX_SNAPSHOT_LAYERS`], the rows and columns at
    /// 256 and at what the keymap holds.
    pub fn from_value(value: &Value) -> Option<Self> {
        let o = value.as_object()?;
        let matrix = o.get("matrix").and_then(Value::as_object);
        let dimension = |key: &str| count(matrix.and_then(|m| m.get(key)));
        let keymap: Vec<Vec<Vec<String>>> = list(o.get("keymap"))
            .iter()
            .map(|layer| {
                list(Some(layer))
                    .iter()
                    .map(|row| {
                        list(Some(row)).iter().map(|cell| text(Some(cell)).unwrap_or_default()).collect()
                    })
                    .collect()
            })
            .collect();
        let layout = match o.get("layout").and_then(Value::as_object).and_then(|l| l.get("keys")) {
            Some(Value::Array(keys)) => {
                let (keys, cells) = keys.iter().map(key_from_value).unzip();
                Some(SnapshotLayout { keys, cells })
            }
            _ => None,
        };
        let widest_rows = keymap.iter().map(Vec::len).max().unwrap_or(0);
        let widest_cols = keymap.iter().flatten().map(Vec::len).max().unwrap_or(0);
        Some(Self {
            uid: text(o.get("uid")).unwrap_or_default(),
            product_name: text(o.get("productName")).unwrap_or_default(),
            saved_at: number(o.get("savedAt")).unwrap_or(0.0),
            layers: count(o.get("layers")).min(MAX_SNAPSHOT_LAYERS),
            rows: dimension("rows").min(MAX_MATRIX_SIDE).min(widest_rows),
            cols: dimension("cols").min(MAX_MATRIX_SIDE).min(widest_cols),
            keymap,
            layout,
            vial_protocol: number(o.get("vialProtocol")).map(|n| n as i32),
        })
    }

    pub fn keys(&self) -> &[KleKey] {
        self.layout.as_ref().map_or(&[], |layout| &layout.keys)
    }

    /// The keycode at a cell, when it is a non-empty string.
    pub fn qmk_id(&self, layer: f64, row: f64, col: f64) -> Option<&str> {
        let index = |n: f64| (n >= 0.0 && n.fract() == 0.0).then_some(n as usize);
        let id = self.keymap.get(index(layer)?)?.get(index(row)?)?.get(index(col)?)?;
        (!id.is_empty()).then_some(id.as_str())
    }

    /// `table` translating with the protocol the snapshot was recorded under.
    pub fn table(&self, table: &KeycodeTable) -> KeycodeTable {
        table.with_protocol(self.vial_protocol)
    }
}

/// What a snapshot is made of.
pub struct SnapshotSource<'a> {
    pub uid: &'a str,
    pub product_name: &'a str,
    pub layers: usize,
    pub rows: usize,
    pub cols: usize,
    pub layout: Option<&'a KeyboardLayout>,
    pub vial_protocol: i32,
}

/// The snapshot a record session saves (without `machineHash`), `None` while
/// no keyboard is loaded. `keycode_at` answers the keymap; `table` is the
/// keyboard's.
pub fn build_keymap_snapshot(
    source: &SnapshotSource<'_>,
    table: &KeycodeTable,
    keycode_at: impl Fn(usize, usize, usize) -> Option<i64>,
    now_ms: f64,
) -> Option<Value> {
    let layout = source.layout?;
    if source.uid == EMPTY_UID || source.layers == 0 || source.rows == 0 || source.cols == 0 {
        return None;
    }
    let keymap = Value::Array(
        (0..source.layers)
            .map(|layer| {
                Value::Array(
                    (0..source.rows)
                        .map(|row| {
                            Value::Array(
                                (0..source.cols)
                                    .map(|col| {
                                        let code = keycode_at(layer, row, col).unwrap_or(0);
                                        Value::from(table.serialize(code).as_str())
                                    })
                                    .collect(),
                            )
                        })
                        .collect(),
                )
            })
            .collect(),
    );
    let object = |fields: Vec<(&str, Value)>| {
        let mut out = Object::with_capacity(fields.len());
        for (name, value) in fields {
            out.insert(name, value);
        }
        Value::from(out)
    };
    let number = |n: usize| Value::Number(n as f64);
    let keys = Value::Array(layout.keys.iter().map(key_to_value).collect());
    Some(object(vec![
        ("uid", Value::from(source.uid)),
        ("productName", Value::from(source.product_name)),
        ("savedAt", Value::Number(now_ms)),
        ("layers", number(source.layers)),
        ("matrix", object(vec![("rows", number(source.rows)), ("cols", number(source.cols))])),
        ("keymap", keymap),
        ("layout", object(vec![("keys", keys)])),
        ("vialProtocol", Value::Number(f64::from(source.vial_protocol))),
    ]))
}

/// `LT1 3` becomes `LT13`, the form the rankings show.
pub fn compact_layer_op(label: &str) -> String {
    const OPS: [&str; 9] = ["LT", "LM", "MO", "DF", "PDF", "TG", "TT", "OSL", "TO"];
    let mut parts = label.splitn(2, pipette_js_whitespace);
    if let (Some(op), Some(rest)) = (parts.next(), parts.next())
        && OPS.contains(&op)
        && !rest.is_empty()
        && rest.bytes().all(|b| b.is_ascii_digit())
    {
        return format!("{op}{rest}");
    }
    label.to_owned()
}

/// `\s` of a JavaScript regular expression.
fn pipette_js_whitespace(c: char) -> bool {
    c.is_whitespace() && c != '\u{85}' || c == '\u{feff}'
}

/// The number of a recorded keycode under `table`, `None` for a name neither
/// this keyboard nor the protocol knows. `table` must translate with the
/// snapshot's protocol ([`KeymapSnapshot::table`]).
pub fn decode_snapshot_qmk_id(table: &KeycodeTable, qmk_id: &str) -> Option<i64> {
    let code = table.deserialize(qmk_id);
    if code != 0 || qmk_id == "KC_NO" {
        return Some(code);
    }
    table.resolve(qmk_id)
}

/// The recorded name of every keycode in the keymap, the first one in layer
/// and row order where two names share a number.
pub fn build_snapshot_qmk_by_code(table: &KeycodeTable, snapshot: &KeymapSnapshot) -> HashMap<i64, String> {
    let table = snapshot.table(table);
    let mut out = HashMap::new();
    for qmk_id in snapshot.keymap.iter().flatten().flatten().filter(|id| !id.is_empty()) {
        if let Some(code) = decode_snapshot_qmk_id(&table, qmk_id) {
            out.entry(code).or_insert_with(|| qmk_id.clone());
        }
    }
    out
}

/// The label of a recorded keycode: `outer(inner)` for a masked one.
pub fn snapshot_code_label(table: &KeycodeTable, qmk_id: &str) -> String {
    let resolved = table.resolve_snapshot_label(qmk_id);
    let outer = compact_layer_op(&resolved.outer);
    let combined = if resolved.inner.is_empty() { outer } else { format!("{outer}({})", resolved.inner) };
    combined.replace('\n', "")
}
