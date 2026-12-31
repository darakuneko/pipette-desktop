// SPDX-License-Identifier: GPL-2.0-or-later
//! The names of the lighting effects, by effect number
//! (`src/shared/constants/lighting.ts`, `rgb_configurator.py`). They are not
//! translated.

/// The underglow effects, each with whether it takes a colour.
pub const RGBLIGHT: [(&str, bool); 37] = [
    ("All Off", false),
    ("Solid Color", true),
    ("Breathing 1", true),
    ("Breathing 2", true),
    ("Breathing 3", true),
    ("Breathing 4", true),
    ("Rainbow Mood 1", false),
    ("Rainbow Mood 2", false),
    ("Rainbow Mood 3", false),
    ("Rainbow Swirl 1", false),
    ("Rainbow Swirl 2", false),
    ("Rainbow Swirl 3", false),
    ("Rainbow Swirl 4", false),
    ("Rainbow Swirl 5", false),
    ("Rainbow Swirl 6", false),
    ("Snake 1", true),
    ("Snake 2", true),
    ("Snake 3", true),
    ("Snake 4", true),
    ("Snake 5", true),
    ("Snake 6", true),
    ("Knight 1", true),
    ("Knight 2", true),
    ("Knight 3", true),
    ("Christmas", true),
    ("Gradient 1", true),
    ("Gradient 2", true),
    ("Gradient 3", true),
    ("Gradient 4", true),
    ("Gradient 5", true),
    ("Gradient 6", true),
    ("Gradient 7", true),
    ("Gradient 8", true),
    ("Gradient 9", true),
    ("Gradient 10", true),
    ("RGB Test", true),
    ("Alternating", true),
];

/// The VialRGB effects.
pub const VIALRGB: [&str; 45] = [
    "Disable",
    "Direct Control",
    "Solid Color",
    "Alphas Mods",
    "Gradient Up Down",
    "Gradient Left Right",
    "Breathing",
    "Band Sat",
    "Band Val",
    "Band Pinwheel Sat",
    "Band Pinwheel Val",
    "Band Spiral Sat",
    "Band Spiral Val",
    "Cycle All",
    "Cycle Left Right",
    "Cycle Up Down",
    "Rainbow Moving Chevron",
    "Cycle Out In",
    "Cycle Out In Dual",
    "Cycle Pinwheel",
    "Cycle Spiral",
    "Dual Beacon",
    "Rainbow Beacon",
    "Rainbow Pinwheels",
    "Raindrops",
    "Jellybean Raindrops",
    "Hue Breathing",
    "Hue Pendulum",
    "Hue Wave",
    "Typing Heatmap",
    "Digital Rain",
    "Solid Reactive Simple",
    "Solid Reactive",
    "Solid Reactive Wide",
    "Solid Reactive Multiwide",
    "Solid Reactive Cross",
    "Solid Reactive Multicross",
    "Solid Reactive Nexus",
    "Solid Reactive Multinexus",
    "Splash",
    "Multisplash",
    "Solid Splash",
    "Solid Multisplash",
    "Pixel Rain",
    "Pixel Fractal",
];

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    /// Each `name: '…'` of the list `list` of lighting.ts, with its
    /// `hasColorPicker`.
    fn recorded(text: &str, list: &str) -> Vec<(String, bool)> {
        let start = text.find(&format!("export const {list}")).unwrap();
        let body = &text[start..start + text[start..].find("\n]").unwrap()];
        body.split("name: '")
            .skip(1)
            .map(|rest| {
                let (name, rest) = rest.split_once('\'').unwrap();
                let entry = rest.split_once('}').map_or(rest, |(entry, _)| entry);
                (name.to_owned(), entry.contains("hasColorPicker: true"))
            })
            .collect()
    }

    #[test]
    fn the_names_are_the_ones_of_the_web_app() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../src/shared/constants/lighting.ts");
        let text = std::fs::read_to_string(path).unwrap();
        let rgblight: Vec<(String, bool)> =
            RGBLIGHT.iter().map(|&(name, colored)| (name.to_owned(), colored)).collect();
        assert_eq!(recorded(&text, "QMK_RGBLIGHT_EFFECTS"), rgblight);
        let vialrgb: Vec<String> =
            recorded(&text, "VIALRGB_EFFECTS").into_iter().map(|(name, _)| name).collect();
        assert_eq!(vialrgb, VIALRGB);
    }
}
