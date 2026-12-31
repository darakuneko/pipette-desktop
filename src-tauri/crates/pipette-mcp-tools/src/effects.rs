// SPDX-License-Identifier: GPL-2.0-or-later
//! The names of the lighting effects, by effect number
//! (`src/shared/constants/lighting.ts`). They are not translated.

/// The underglow effects.
pub(crate) const RGBLIGHT: [&str; 37] = [
    "All Off",
    "Solid Color",
    "Breathing 1",
    "Breathing 2",
    "Breathing 3",
    "Breathing 4",
    "Rainbow Mood 1",
    "Rainbow Mood 2",
    "Rainbow Mood 3",
    "Rainbow Swirl 1",
    "Rainbow Swirl 2",
    "Rainbow Swirl 3",
    "Rainbow Swirl 4",
    "Rainbow Swirl 5",
    "Rainbow Swirl 6",
    "Snake 1",
    "Snake 2",
    "Snake 3",
    "Snake 4",
    "Snake 5",
    "Snake 6",
    "Knight 1",
    "Knight 2",
    "Knight 3",
    "Christmas",
    "Gradient 1",
    "Gradient 2",
    "Gradient 3",
    "Gradient 4",
    "Gradient 5",
    "Gradient 6",
    "Gradient 7",
    "Gradient 8",
    "Gradient 9",
    "Gradient 10",
    "RGB Test",
    "Alternating",
];

/// The VialRGB effects.
pub(crate) const VIALRGB: [&str; 45] = [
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

/// The name of effect `index`.
pub(crate) fn name(names: &[&'static str], index: u16) -> Option<&'static str> {
    names.get(usize::from(index)).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_are_the_ones_of_the_web_app() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../src/shared/constants/lighting.ts");
        let text = std::fs::read_to_string(path).expect("lighting.ts");
        for (list, names) in [("QMK_RGBLIGHT_EFFECTS", &RGBLIGHT[..]), ("VIALRGB_EFFECTS", &VIALRGB[..])] {
            let start = text.find(&format!("export const {list}")).expect("the list");
            let body = &text[start..start + text[start..].find("\n]").expect("its end")];
            let recorded: Vec<&str> =
                body.split("name: '").skip(1).filter_map(|rest| rest.split('\'').next()).collect();
            assert_eq!(recorded, names, "{list}");
        }
    }
}
