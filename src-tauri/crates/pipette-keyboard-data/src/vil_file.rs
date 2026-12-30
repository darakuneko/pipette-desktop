// SPDX-License-Identifier: GPL-2.0-or-later
//! The keyboard file of `.pipette` snapshots and `.vil` saves
//! (`src/shared/vil-file.ts`).
//!
//! A [`VilFile`] keeps the parsed JSON object, so that a file is written back
//! with the properties it had, unknown ones included, in their order.

use pipette_js_json::{Object, ParseError, Value};
use pipette_keycodes::is_keycode_value;

use crate::favorite_data::has_valid_fav_keycodes;
use crate::favorite_types::ENTRY_TYPES;
use crate::js;

/// The format version of the files this build writes.
pub const VILFILE_CURRENT_VERSION: u32 = 2;

#[derive(Debug, thiserror::Error)]
pub enum VilParseError {
    #[error(transparent)]
    Json(#[from] ParseError),
    #[error("Not a keyboard file")]
    NotVilFile,
}

/// Whether `data` is a keyboard definition as far as a file needs one.
pub fn is_keyboard_definition(data: &Value) -> bool {
    let Some(data) = data.as_object() else { return false };
    let Some(matrix) = js::record(data.get("matrix")) else { return false };
    if js::number(matrix.get("rows")).is_none() || js::number(matrix.get("cols")).is_none() {
        return false;
    }
    let Some(layouts) = js::record(data.get("layouts")) else { return false };
    if js::array(layouts.get("keymap")).is_none() {
        return false;
    }
    if let Some(dynamic) = data.get("dynamic_keymap")
        && *dynamic != Value::Null
    {
        let Some(dynamic) = dynamic.as_object() else { return false };
        let count = dynamic.get("layer_count");
        if !js::nullish(count)
            && !js::number(count).is_some_and(|n| js::is_integer(n) && (1.0..=32.0).contains(&n))
        {
            return false;
        }
    }
    true
}

/// Whether `data` is a keyboard file of either version.
pub fn is_vil_file(data: &Value) -> bool {
    let Some(obj) = data.as_object() else { return false };
    let version = obj.get("version");
    if version.is_some() && !js::number(version).is_some_and(|v| js::is_integer(v) && v >= 1.0) {
        return false;
    }
    let is_array = |key: &str| js::array(obj.get(key)).is_some();
    let core = js::string(obj.get("uid")).is_some()
        && js::is_object(obj.get("keymap"))
        && js::is_object(obj.get("encoderLayout"))
        && is_array("macros")
        && js::number(obj.get("layoutOptions")).is_some()
        && ["tapDance", "combo", "keyOverride", "altRepeatKey"].into_iter().all(is_array)
        && js::is_object(obj.get("qmkSettings"))
        && obj.get("layerNames").is_none_or(|names| {
            js::array(Some(names)).is_some_and(|n| n.iter().all(|v| js::string(Some(v)).is_some()))
        })
        && matches!(obj.get("macroJson"), None | Some(Value::Null | Value::Array(_)));
    if !core {
        return false;
    }
    let definition = obj.get("definition");
    if js::number(version) == Some(2.0) && definition.is_none() {
        return false;
    }
    definition.is_none_or(is_keyboard_definition)
}

/// What [`VilFile::migrate_to_v2`] embeds.
#[derive(Clone, Debug, Default)]
pub struct MigrationContext {
    pub definition: Option<Value>,
    pub via_protocol: Option<f64>,
    pub vial_protocol: Option<f64>,
    pub feature_flags: Option<f64>,
}

/// A keyboard file that passed [`is_vil_file`], or one built by this crate.
#[derive(Clone, Debug, PartialEq)]
pub struct VilFile(Object);

impl VilFile {
    pub fn from_value(value: Value) -> Result<Self, VilParseError> {
        match value {
            Value::Object(object) if is_vil_file(&Value::Object(object.clone())) => Ok(Self(object)),
            _ => Err(VilParseError::NotVilFile),
        }
    }

    pub fn parse(text: &str) -> Result<Self, VilParseError> {
        Self::from_value(pipette_js_json::parse(text)?)
    }

    pub(crate) fn from_object(object: Object) -> Self {
        Self(object)
    }

    pub fn object(&self) -> &Object {
        &self.0
    }

    pub fn to_value(&self) -> Value {
        Value::Object(self.0.clone())
    }

    /// The text of a `.pipette` file.
    pub fn to_json_pretty(&self) -> String {
        js::pretty(&self.to_value())
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0.get(key)
    }

    /// Sets a property; one the file has keeps its place.
    pub fn set(&mut self, key: &str, value: Value) {
        self.0.insert(key, value);
    }

    /// Sets a property, or removes it when `value` is `None`.
    pub(crate) fn set_or_remove(&mut self, key: &str, value: Option<Value>) {
        match value {
            Some(value) => {
                self.0.insert(key, value);
            }
            None => {
                self.0.remove(key);
            }
        }
    }

    /// The `uid` text, `0x` and hex digits in files this app writes.
    pub fn uid(&self) -> String {
        js::string(self.get("uid")).map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
    }

    /// The numbers of the macro buffer. An element that is not a number is
    /// NaN.
    pub fn macros(&self) -> Vec<f64> {
        js::array(self.get("macros"))
            .map(|items| items.iter().map(|v| js::number(Some(v)).unwrap_or(f64::NAN)).collect())
            .unwrap_or_default()
    }

    /// The named macros, when the file has them.
    pub fn macro_json(&self) -> Option<&Vec<Value>> {
        js::array(self.get("macroJson"))
    }

    /// The Vial protocol the file says, when it says a number.
    pub fn vial_protocol(&self) -> Option<f64> {
        js::number(self.get("vialProtocol"))
    }

    pub fn layer_names(&self) -> Option<&Vec<Value>> {
        js::array(self.get("layerNames"))
    }

    pub fn definition(&self) -> Option<&Value> {
        self.get("definition")
    }

    /// Whether the file is older than the current format.
    pub fn is_v1(&self) -> bool {
        let version = self.get("version");
        version.is_none() || js::to_number(version) < f64::from(VILFILE_CURRENT_VERSION)
    }

    /// The file with the definition and protocol of a keyboard embedded.
    /// A property the context lacks is not written.
    pub fn migrate_to_v2(&self, context: &MigrationContext) -> VilFile {
        let mut file = self.clone();
        file.set("version", js::num(f64::from(VILFILE_CURRENT_VERSION)));
        file.set_or_remove("definition", context.definition.clone());
        file.set_or_remove("viaProtocol", context.via_protocol.map(js::num));
        file.set_or_remove("vialProtocol", context.vial_protocol.map(js::num));
        file.set_or_remove("featureFlags", context.feature_flags.map(js::num));
        file
    }

    /// Whether every keycode of the file is a keycode value: the check before
    /// an imported file is written to a keyboard. -1 in the encoder layout
    /// marks an encoder number the keyboard does not have.
    pub fn has_valid_keycodes(&self) -> bool {
        let values = |key: &str| js::entries(self.get(key)).unwrap_or_default();
        let keycode = |v: &Value| js::number(Some(v)).is_some_and(is_keycode_value);
        values("keymap").iter().all(|(_, v)| keycode(v))
            && values("encoderLayout").iter().all(|(_, v)| js::number(Some(v)) == Some(-1.0) || keycode(v))
            && ENTRY_TYPES.into_iter().all(|ty| {
                js::array(self.get(ty.name()))
                    .is_some_and(|items| items.iter().all(|entry| has_valid_fav_keycodes(ty, entry)))
            })
    }
}

/// `parseInt(text, 10)`.
fn parse_int(text: &str) -> f64 {
    let text = text.trim_start_matches(js::is_js_space);
    let negative = text.starts_with('-');
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    let end = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
    let value: f64 = digits[..end].parse().unwrap_or(f64::NAN);
    if negative { -value } else { value }
}

/// The number of layers of a keymap record with `"layer,row,col"` keys.
pub fn derive_layer_count(keymap: &Value) -> f64 {
    let keys = js::entries(Some(keymap)).unwrap_or_default();
    if keys.is_empty() {
        return 1.0;
    }
    let max = keys.iter().fold(0.0, |max, (key, _)| {
        let key = key.to_string_lossy();
        let layer = parse_int(key.split(',').next().unwrap_or_default());
        if layer > max { layer } else { max }
    });
    max + 1.0
}
