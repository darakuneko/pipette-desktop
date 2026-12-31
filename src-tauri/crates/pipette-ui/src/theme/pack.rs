// SPDX-License-Identifier: GPL-2.0-or-later
//! A theme pack file laid over the built-in palette of its colour scheme.

use pipette_js_json::Value;
use pipette_pack_stores::theme_validate::{OPTIONAL_THEME_COLOR_KEYS, THEME_COLOR_KEYS, validate_theme_pack};

use super::color::parse_css_color;
use super::simulated::derive_complement;
use super::{ColorScheme, Palette};

/// A theme pack that passed the pack store's check.
#[derive(Clone, Debug, PartialEq)]
pub struct ThemePack {
    pub name: String,
    pub scheme: ColorScheme,
    /// The pack's colour texts by token name; only the names it has.
    colors: Vec<(&'static str, String)>,
}

/// Why a theme pack was not read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackError(pub String);

impl std::fmt::Display for PackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PackError {}

impl ThemePack {
    /// Reads the text of a pack file.
    pub fn from_json(text: &str) -> Result<Self, PackError> {
        let value = pipette_js_json::parse(text).map_err(|error| PackError(error.to_string()))?;
        Self::from_value(&value)
    }

    /// Reads a parsed pack, as the pack store holds it.
    pub fn from_value(value: &Value) -> Result<Self, PackError> {
        let checked = validate_theme_pack(Some(value));
        let Some((name, _)) = checked.header.as_ref() else {
            return Err(PackError(checked.joined_errors().to_string_lossy().into_owned()));
        };
        let body = value.as_object();
        let text = |value: Option<&Value>| match value {
            Some(Value::String(text)) => Some(text.to_string_lossy().into_owned()),
            _ => None,
        };
        let scheme = match text(body.and_then(|body| body.get("colorScheme"))).as_deref() {
            Some("dark") => ColorScheme::Dark,
            _ => ColorScheme::Light,
        };
        let colors = body.and_then(|body| body.get("colors")).and_then(Value::as_object);
        let colors = THEME_COLOR_KEYS
            .iter()
            .chain(OPTIONAL_THEME_COLOR_KEYS.iter())
            .filter_map(|key| Some((*key, text(colors.and_then(|colors| colors.get(key)))?)))
            .collect();
        Ok(Self { name: name.to_string_lossy().into_owned(), scheme, colors })
    }

    /// The colour text the pack gives `name`.
    pub fn color(&self, name: &str) -> Option<&str> {
        self.colors.iter().find(|(key, _)| *key == name).map(|(_, value)| value.as_str())
    }

    /// The pack over the built-in palette of its scheme. A token the pack
    /// does not set, or sets to a value that is no colour, keeps the built-in
    /// one.
    pub fn palette(&self) -> Palette {
        let builtin = Palette::builtin(self.scheme);
        let mut palette = builtin;
        for (key, value) in &self.colors {
            if let (Some(slot), Some(color)) = (palette.slot(key), parse_css_color(value)) {
                *slot = color;
            }
        }
        if self.color("key-label-simulated").is_none() {
            let source = self.color("key-label-remap").unwrap_or_default();
            palette.key_label_simulated = derive_complement(source, self.scheme, builtin.key_label_simulated);
        }
        if self.color("wire-row").is_none() {
            palette.wire_row = palette.accent;
        }
        if self.color("wire-col").is_none() {
            let source = self.color("accent").unwrap_or_default();
            palette.wire_col = derive_complement(source, self.scheme, builtin.wire_col);
        }
        palette.derive_mixes();
        palette
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::color::hex;

    fn pack(colors_extra: &str, scheme: &str) -> ThemePack {
        let mut colors: Vec<String> =
            THEME_COLOR_KEYS.iter().map(|key| format!(r##""{key}": "#102030""##)).collect();
        if !colors_extra.is_empty() {
            colors.push(colors_extra.to_owned());
        }
        let text = format!(
            r#"{{"name": "T", "version": "1.0.0", "colorScheme": "{scheme}", "colors": {{{}}}}}"#,
            colors.join(",")
        );
        ThemePack::from_json(&text).expect("a valid pack")
    }

    #[test]
    fn surface_hover_stays_the_built_in_one_of_the_scheme() {
        let palette = pack("", "dark").palette();
        assert_eq!(palette.surface, hex(0x102030));
        assert_eq!(palette.surface_hover, Palette::builtin(ColorScheme::Dark).surface_hover);
    }

    #[test]
    fn optional_colours_are_the_packs_own_or_derived() {
        let own = pack(
            r##""wire-row": "#010101", "wire-col": "#020202", "key-label-simulated": "#030303""##,
            "light",
        );
        let palette = own.palette();
        assert_eq!(palette.wire_row, hex(0x010101));
        assert_eq!(palette.wire_col, hex(0x020202));
        assert_eq!(palette.key_label_simulated, hex(0x030303));

        let derived = pack("", "light").palette();
        assert_eq!(derived.wire_row, derived.accent);
        assert_eq!(derived.wire_col, derive_complement("#102030", ColorScheme::Light, hex(0)));
        assert_eq!(derived.key_label_simulated, derived.wire_col);
    }

    #[test]
    fn an_invalid_pack_is_refused() {
        let error = ThemePack::from_json(r#"{"name": "T"}"#).expect_err("no colours");
        assert!(error.0.contains("colors must be an object"), "{error}");
        assert!(ThemePack::from_json("not json").is_err());
    }
}
