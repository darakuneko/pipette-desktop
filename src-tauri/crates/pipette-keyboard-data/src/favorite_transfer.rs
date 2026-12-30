// SPDX-License-Identifier: GPL-2.0-or-later
//! The export and import of favorites (`src/shared/favorite-transfer.ts`):
//! stored favorites hold keycode numbers, export files their names at the
//! file's Vial protocol.
//!
//! Names are those of the keycodes without a connected keyboard, whatever
//! keyboard is on screen.

use std::sync::LazyLock;

use pipette_entry_store::ts_for_export_filename;
use pipette_js_json::{JsString, Object, ParseError, Value};
use pipette_keyboard_stores::FavoriteImport;
use pipette_keycodes::KeycodeTable;
use pipette_time::iso_8601_millis;

use crate::favorite_data::{
    build_fav_export_file, deserialize_fav_data, has_valid_fav_keycodes, is_favorite_data_file,
    is_valid_fav_export_file, serialize_fav_data,
};
use crate::favorite_types::{FavoriteType, export_key, type_of_export_key};
use crate::js;

static DEFAULT_TABLE: LazyLock<KeycodeTable> = LazyLock::new(|| KeycodeTable::new(6));

/// The protocol number that names keycodes as `setProtocol(protocol)` does:
/// only 6 itself selects the protocol 6 numbers.
pub(crate) fn table_protocol(protocol: f64) -> i32 {
    if js::is_integer(protocol) && protocol.abs() <= f64::from(i32::MAX) { protocol as i32 } else { 0 }
}

#[derive(Debug, thiserror::Error)]
pub enum FavoriteTransferError {
    #[error(transparent)]
    Json(#[from] ParseError),
    #[error("Invalid export file format")]
    InvalidFile,
    #[error("Entry unreadable")]
    EntryUnreadable,
    #[error("Entry data is empty")]
    EntryEmpty,
    #[error("Missing data field")]
    MissingData,
    #[error("No matching data found for this type")]
    NoMatchingData,
    #[error("Invalid keycode value")]
    InvalidKeycode,
    #[error("Invalid favorite type")]
    InvalidType,
}

/// An export file to save.
#[derive(Clone, Debug, PartialEq)]
pub struct ExportFile {
    pub default_filename: String,
    /// Two-space indented JSON.
    pub content: String,
}

fn serialized(scope: FavoriteType, vial_protocol: f64, data: &Value) -> Value {
    let table = DEFAULT_TABLE.with_protocol(Some(table_protocol(vial_protocol)));
    serialize_fav_data(scope, data, |code| table.serialize(code))
}

fn deserialized(ty: FavoriteType, vial_protocol: Option<f64>, data: &Value) -> Value {
    let table = DEFAULT_TABLE.with_protocol(vial_protocol.map(table_protocol));
    // A name of a keycode no keyboard is connected for (M1, USER01) keeps its
    // number.
    deserialize_fav_data(ty, data, |name| table.try_deserialize(name))
}

/// The export entry of a stored favorite, or `None` when its body is not
/// JSON or has no `data`.
pub fn favorite_export_entry(
    scope: FavoriteType,
    vial_protocol: f64,
    label: Option<&Value>,
    saved_at: Option<&Value>,
    body: &str,
) -> Option<Value> {
    let parsed = pipette_js_json::parse(body).ok()?;
    let data = parsed.as_object()?.get("data").filter(|data| **data != Value::Null)?;
    Some(Value::Object(js::object([
        ("label", label.cloned()),
        ("savedAt", saved_at.cloned()),
        ("data", Some(serialized(scope, vial_protocol, data))),
    ])))
}

/// The categories of an export of `scope` favorites: none when there are no
/// entries.
pub fn favorite_export_categories(scope: FavoriteType, entries: Vec<Value>) -> Object {
    let mut categories = Object::new();
    if !entries.is_empty() {
        categories.insert(export_key(scope), Value::Array(entries));
    }
    categories
}

/// The default name of an export file made at `now_ms`; `current` for the
/// export of the editor's value.
pub fn favorite_export_filename(scope: FavoriteType, now_ms: i64, current: bool) -> String {
    let current = if current { "-current" } else { "" };
    format!("pipette-fav-{}{current}-{}.json", export_key(scope), ts_for_export_filename(now_ms))
}

/// The export file of stored favorites, each a `{label, savedAt, body}` as
/// `read_favorites_for_export` gives them. One that cannot be read is left
/// out; the export of a `single` entry fails when that leaves nothing.
pub fn build_favorite_export(
    scope: FavoriteType,
    vial_protocol: f64,
    bodies: &[Value],
    single: bool,
    now_ms: i64,
) -> Result<ExportFile, FavoriteTransferError> {
    let entries: Vec<Value> = bodies
        .iter()
        .filter_map(|stored| {
            let stored = stored.as_object()?;
            let body = js::string(stored.get("body"))?.to_string_lossy();
            favorite_export_entry(scope, vial_protocol, stored.get("label"), stored.get("savedAt"), &body)
        })
        .collect();
    if single && entries.is_empty() {
        return Err(FavoriteTransferError::EntryUnreadable);
    }
    let categories = favorite_export_categories(scope, entries);
    let file = build_fav_export_file(vial_protocol, categories, &iso_8601_millis(now_ms));
    Ok(ExportFile {
        default_filename: favorite_export_filename(scope, now_ms, false),
        content: js::pretty(&file),
    })
}

/// The export file of the editor's current value, which `data_json` holds as
/// `{type, data}`.
pub fn build_current_favorite_export(
    scope: FavoriteType,
    vial_protocol: f64,
    data_json: &str,
    now_ms: i64,
) -> Result<ExportFile, FavoriteTransferError> {
    let parsed = pipette_js_json::parse(data_json)?;
    let data = parsed
        .as_object()
        .and_then(|o| o.get("data"))
        .filter(|data| **data != Value::Null)
        .ok_or(FavoriteTransferError::MissingData)?;
    let entry = js::object([
        ("label", Some(js::text("Current"))),
        ("savedAt", Some(js::text(&iso_8601_millis(now_ms)))),
        ("data", Some(serialized(scope, vial_protocol, data))),
    ]);
    let categories = favorite_export_categories(scope, vec![Value::Object(entry)]);
    let file = build_fav_export_file(vial_protocol, categories, &iso_8601_millis(now_ms));
    Ok(ExportFile {
        default_filename: favorite_export_filename(scope, now_ms, true),
        content: js::pretty(&file),
    })
}

/// The export JSON a Hub post of one stored favorite carries, unindented.
pub fn favorite_hub_export(
    scope: FavoriteType,
    vial_protocol: f64,
    label: Option<&Value>,
    saved_at: Option<&Value>,
    body: &str,
    now_ms: i64,
) -> Result<String, FavoriteTransferError> {
    pipette_js_json::parse(body)?;
    let entry = favorite_export_entry(scope, vial_protocol, label, saved_at, body)
        .ok_or(FavoriteTransferError::EntryEmpty)?;
    let categories = favorite_export_categories(scope, vec![entry]);
    Ok(pipette_js_json::stringify(&build_fav_export_file(
        vial_protocol,
        categories,
        &iso_8601_millis(now_ms),
    )))
}

/// The export file in `raw`.
pub fn read_favorite_export_file(raw: &str) -> Result<Object, FavoriteTransferError> {
    let parsed = pipette_js_json::parse(raw)?;
    match parsed {
        Value::Object(file) if is_valid_fav_export_file(&Value::Object(file.clone())) => Ok(file),
        _ => Err(FavoriteTransferError::InvalidFile),
    }
}

/// The first `scope` favorite of `file`, with its keycodes as numbers, to put
/// in the editor.
pub fn favorite_data_for_current(scope: FavoriteType, file: &Object) -> Result<Value, FavoriteTransferError> {
    let data = js::record(file.get("categories"))
        .and_then(|c| js::array(c.get(export_key(scope))))
        .and_then(|entries| entries.first())
        .and_then(|entry| entry.as_object())
        .and_then(|entry| entry.get("data"))
        .ok_or(FavoriteTransferError::NoMatchingData)?;
    let data = deserialized(scope, js::number(file.get("vial_protocol")), data);
    if has_valid_fav_keycodes(scope, &data) { Ok(data) } else { Err(FavoriteTransferError::InvalidKeycode) }
}

/// The data of an imported `ty` favorite with its keycodes as numbers, or
/// `None` when it is not a valid favorite of that type.
pub fn favorite_import_data(ty: FavoriteType, vial_protocol: Option<f64>, data: &Value) -> Option<Value> {
    let data = deserialized(ty, vial_protocol, data);
    let file = Value::Object(js::object([("type", Some(js::text(ty.name()))), ("data", Some(data.clone()))]));
    (is_favorite_data_file(&file, ty) && has_valid_fav_keycodes(ty, &data)).then_some(data)
}

/// The body file text of a `ty` favorite: what a save of the editor's value
/// and an import write.
pub fn favorite_body(ty: FavoriteType, data: &Value) -> String {
    let body = js::object([("type", Some(js::text(ty.name()))), ("data", Some(data.clone()))]);
    pipette_js_json::stringify(&Value::Object(body))
}

/// The favorites of one category, to import into the `ty` store.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportBatch {
    pub ty: FavoriteType,
    pub entries: Vec<FavoriteImport>,
}

/// What an import writes: `batches` in the file's category order (a category
/// without a valid entry still has one) and the entries `skipped`. With a
/// `failure`, the import writes the batches and then fails with it.
#[derive(Debug)]
pub struct ImportPlan {
    pub batches: Vec<ImportBatch>,
    pub skipped: usize,
    pub failure: Option<FavoriteTransferError>,
}

/// The import of `file`, which [`read_favorite_export_file`] accepted.
pub fn plan_favorite_import(file: &Object) -> ImportPlan {
    let mut plan = ImportPlan { batches: Vec::new(), skipped: 0, failure: None };
    let protocol = js::number(file.get("vial_protocol"));
    let text = |entry: &Object, key: &str| js::string(entry.get(key)).cloned().unwrap_or_else(|| "".into());
    for (category, entries) in js::record(file.get("categories")).into_iter().flat_map(Object::iter) {
        let Some(entries) = js::array(Some(entries)) else { continue };
        let Some(ty) = type_of_export_key(&category.to_string_lossy()) else {
            plan.failure = Some(FavoriteTransferError::InvalidType);
            break;
        };
        let mut valid = Vec::new();
        for entry in entries.iter().filter_map(Value::as_object) {
            let data = entry.get("data").and_then(|data| favorite_import_data(ty, protocol, data));
            let Some(data) = data else {
                plan.skipped += 1;
                continue;
            };
            valid.push(FavoriteImport {
                label: text(entry, "label"),
                saved_at: text(entry, "savedAt"),
                body: JsString::from(favorite_body(ty, &data)),
            });
        }
        plan.batches.push(ImportBatch { ty, entries: valid });
    }
    plan
}
