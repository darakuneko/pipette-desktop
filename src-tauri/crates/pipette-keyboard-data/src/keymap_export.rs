// SPDX-License-Identifier: GPL-2.0-or-later
//! The QMK `keymap.c` of a keymap (`src/shared/keymap-export.ts`).

use pipette_js_json::{Object, Value};

use crate::js;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum KeymapExportError {
    #[error("matrix dimensions unavailable")]
    Dimensions,
    #[error("The keyboard is too large to write")]
    TooLarge,
    #[error("A keycode of the keymap cannot be read")]
    Keycode,
    #[error("A custom keycode of the definition cannot be read")]
    CustomKeycode,
}

pub struct KeymapExportInput<'a> {
    pub layers: f64,
    pub matrix_rows: f64,
    pub matrix_cols: f64,
    /// `"layer,row,col"` to keycode.
    pub keymap: &'a Object,
    /// `"layer,index,direction"` to keycode.
    pub encoder_layout: &'a Object,
    pub encoder_count: f64,
    /// The keycode's text, as `serialize_for_c_export` of a keycode table
    /// gives it.
    pub serialize_keycode: &'a dyn Fn(i64) -> String,
    /// `customKeycodes` of the definition.
    pub custom_keycodes: Option<&'a Value>,
}

/// Most matrix or encoder positions written; a keyboard has far fewer.
const MAX_CELLS: f64 = 1_000_000.0;

fn count(limit: f64) -> u32 {
    limit.clamp(0.0, MAX_CELLS) as u32
}

impl KeymapExportInput<'_> {
    fn name(&self, keys: &Object, key: &str) -> Result<String, KeymapExportError> {
        let code = match keys.get(key) {
            None | Some(Value::Null) => 0,
            Some(Value::Number(n)) if js::is_integer(*n) => *n as i64,
            Some(_) => return Err(KeymapExportError::Keycode),
        };
        Ok((self.serialize_keycode)(code))
    }

    fn layer_matrix(&self, layer: u32) -> Result<String, KeymapExportError> {
        let rows = (0..count(self.matrix_rows))
            .map(|r| {
                let codes = (0..count(self.matrix_cols))
                    .map(|c| self.name(self.keymap, &format!("{layer},{r},{c}")))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(format!("        {{ {} }}", codes.join(", ")))
            })
            .collect::<Result<Vec<_>, KeymapExportError>>()?;
        Ok(format!("    [{layer}] = {{\n{}\n    }}", rows.join(",\n")))
    }

    fn encoder_layer(&self, layer: u32) -> Result<String, KeymapExportError> {
        let entries = (0..self.encoder_count.ceil().clamp(0.0, MAX_CELLS) as u32)
            .map(|i| {
                // Direction 0 is clockwise, 1 counterclockwise.
                let cw = self.name(self.encoder_layout, &format!("{layer},{i},0"))?;
                let ccw = self.name(self.encoder_layout, &format!("{layer},{i},1"))?;
                Ok(format!("ENCODER_CCW_CW({ccw}, {cw})"))
            })
            .collect::<Result<Vec<_>, KeymapExportError>>()?;
        Ok(format!("    [{layer}] = {{ {} }}", entries.join(", ")))
    }
}

/// The `enum custom_keycodes` of the definition's keycodes.
fn custom_keycode_enum(custom: Option<&Value>) -> Result<Option<String>, KeymapExportError> {
    let Some(Value::Array(custom)) = custom else { return Ok(None) };
    if custom.is_empty() {
        return Ok(None);
    }
    let mut lines = vec!["enum custom_keycodes {".to_owned()];
    for (i, keycode) in custom.iter().enumerate() {
        if *keycode == Value::Null {
            return Err(KeymapExportError::CustomKeycode);
        }
        let name = match js::property(Some(keycode), "name") {
            None | Some(Value::Null) => format!("USER{i:02}"),
            name => pipette_js_json::js_string(name),
        };
        lines.push(if i == 0 { format!("    {name} = QK_KB_0,") } else { format!("    {name},") });
    }
    lines.push("};".to_owned());
    Ok(Some(lines.join("\n")))
}

pub fn generate_keymap_c(input: &KeymapExportInput<'_>) -> Result<String, KeymapExportError> {
    let dimension = |n: f64| js::is_integer(n) && n > 0.0;
    if !dimension(input.matrix_rows) || !dimension(input.matrix_cols) {
        return Err(KeymapExportError::Dimensions);
    }
    // `Array.from({ length })` cuts the fraction off.
    let layers = input.layers.max(0.0).trunc();
    let cells = layers.max(1.0) * input.matrix_rows * input.matrix_cols.max(input.encoder_count.ceil());
    if cells > MAX_CELLS {
        return Err(KeymapExportError::TooLarge);
    }
    let layers = count(layers);
    let blocks = (0..layers).map(|l| input.layer_matrix(l)).collect::<Result<Vec<_>, _>>()?;

    let mut sections = vec![
        "/* SPDX-License-Identifier: GPL-2.0-or-later */".to_owned(),
        "#include QMK_KEYBOARD_H".to_owned(),
        String::new(),
    ];
    if let Some(block) = custom_keycode_enum(input.custom_keycodes)? {
        sections.push(block);
        sections.push(String::new());
    }
    sections.extend([
        "/* Keymap is written in raw matrix order, keymaps[layer][row][col]; unwired".to_owned(),
        " * matrix positions are KC_NO. This is what the LAYOUT() macro expands to. */".to_owned(),
        "const uint16_t PROGMEM keymaps[][MATRIX_ROWS][MATRIX_COLS] = {".to_owned(),
        format!("{},", blocks.join(",\n")),
        "};".to_owned(),
    ]);
    if input.encoder_count > 0.0 {
        let blocks = (0..layers).map(|l| input.encoder_layer(l)).collect::<Result<Vec<_>, _>>()?;
        sections.extend([
            String::new(),
            "const uint16_t PROGMEM encoder_map[][NUM_ENCODERS][NUM_DIRECTIONS] = {".to_owned(),
            format!("{},", blocks.join(",\n")),
            "};".to_owned(),
        ]);
    }
    Ok(sections.join("\n") + "\n")
}
