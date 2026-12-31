// SPDX-License-Identifier: GPL-2.0-or-later
//! The semantic colour tokens of src/renderer/style.css, light and dark.
//! A test (tests/style_css.rs) compares every value with that file.

use gpui_kit::Rgba;

use super::ColorScheme;
use super::color::{hex, mix_srgb};

macro_rules! palette {
    ($($(#[$doc:meta])* $field:ident = $name:literal,)*) => {
        /// One resolved set of the colour tokens, named as the CSS custom
        /// properties are.
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct Palette {
            $($(#[$doc])* pub $field: Rgba,)*
        }

        impl Palette {
            /// Every token name, without the leading `--`.
            pub const NAMES: &'static [&'static str] = &[$($name,)*];

            /// The token `name`.
            pub fn get(&self, name: &str) -> Option<Rgba> {
                match name {
                    $($name => Some(self.$field),)*
                    _ => None,
                }
            }

            pub(crate) fn slot(&mut self, name: &str) -> Option<&mut Rgba> {
                match name {
                    $($name => Some(&mut self.$field),)*
                    _ => None,
                }
            }
        }
    };
}

palette! {
    surface = "surface",
    surface_alt = "surface-alt",
    surface_dim = "surface-dim",
    surface_hover = "surface-hover",
    surface_raised = "surface-raised",
    content = "content",
    content_secondary = "content-secondary",
    content_muted = "content-muted",
    content_inverse = "content-inverse",
    edge = "edge",
    edge_subtle = "edge-subtle",
    edge_strong = "edge-strong",
    accent = "accent",
    accent_hover = "accent-hover",
    accent_alt = "accent-alt",
    success = "success",
    warning = "warning",
    danger = "danger",
    pending = "pending",
    key_bg = "key-bg",
    key_bg_hover = "key-bg-hover",
    key_bg_active = "key-bg-active",
    key_border = "key-border",
    key_shadow = "key-shadow",
    key_label = "key-label",
    key_sublabel = "key-sublabel",
    /// Legends of a remap the keyboard really types.
    key_label_remap = "key-label-remap",
    /// Legends showing what a rewrite would produce.
    key_label_simulated = "key-label-simulated",
    key_bg_multi_selected = "key-bg-multi-selected",
    /// The outer half of a masked key. Derived.
    key_mask_bg = "key-mask-bg",
    /// View Matrix's duplicate position fill. Derived.
    key_bg_duplicate = "key-bg-duplicate",
    wire_row = "wire-row",
    wire_col = "wire-col",
    tab_bg_active = "tab-bg-active",
    tab_text = "tab-text",
    tab_text_active = "tab-text-active",
    picker_bg = "picker-bg",
    picker_item_bg = "picker-item-bg",
    picker_item_hover = "picker-item-hover",
    picker_item_text = "picker-item-text",
    picker_item_border = "picker-item-border",
}

impl Palette {
    /// The built-in palette of `scheme`.
    pub fn builtin(scheme: ColorScheme) -> Self {
        let mut palette = match scheme {
            ColorScheme::Light => light(),
            ColorScheme::Dark => dark(),
        };
        palette.derive_mixes();
        palette.wire_row = palette.accent;
        palette
    }

    /// Sets the tokens the stylesheet computes from others.
    pub(crate) fn derive_mixes(&mut self) {
        self.key_mask_bg = mix_srgb(self.key_bg, 0.7, self.surface, 0.3);
        self.key_bg_duplicate = mix_srgb(self.warning, 0.45, self.key_bg, 0.55);
    }

    /// The palette of a surface that shows simulated legends: the remap tint
    /// is the simulated one (`.remap-simulated`).
    pub fn simulated(mut self) -> Self {
        self.key_label_remap = self.key_label_simulated;
        self
    }

    /// The selected-key fill of the keyboard picker (`.picker-hover-keys`).
    pub fn picker_multi_selected(&self) -> Rgba {
        super::color::with_alpha(self.accent, 0.2)
    }
}

fn light() -> Palette {
    Palette {
        surface: hex(0xf5f6f8),
        surface_alt: hex(0xffffff),
        surface_dim: hex(0xebedf2),
        surface_hover: hex(0xebedf2),
        surface_raised: hex(0xffffff),
        content: hex(0x1a1d27),
        content_secondary: hex(0x5c6478),
        content_muted: hex(0x8b94a8),
        content_inverse: hex(0xffffff),
        edge: hex(0xd8dce6),
        edge_subtle: hex(0xe8ebf0),
        edge_strong: hex(0xb8bfcf),
        accent: hex(0x2563eb),
        accent_hover: hex(0x3b82f6),
        accent_alt: hex(0x0ea5e9),
        success: hex(0x10b981),
        warning: hex(0xf59e0b),
        danger: hex(0xef4444),
        pending: hex(0xea580c),
        key_bg: hex(0xffffff),
        key_bg_hover: hex(0xf0f2f7),
        key_bg_active: hex(0x2563eb),
        key_border: hex(0xc8cdd8),
        key_shadow: hex(0xb0b8c8),
        key_label: hex(0x1f2937),
        key_sublabel: hex(0x7c8598),
        key_label_remap: hex(0x0000ff),
        key_label_simulated: hex(0x9333ea),
        key_bg_multi_selected: hex(0x93bbfd),
        key_mask_bg: hex(0),
        key_bg_duplicate: hex(0),
        wire_row: hex(0),
        wire_col: hex(0xeaa715),
        tab_bg_active: hex(0x2563eb),
        tab_text: hex(0x6b7280),
        tab_text_active: hex(0xffffff),
        picker_bg: hex(0xf8f9fb),
        picker_item_bg: hex(0xffffff),
        picker_item_hover: hex(0xeef0f5),
        picker_item_text: hex(0x374151),
        picker_item_border: hex(0xdfe3eb),
    }
}

fn dark() -> Palette {
    Palette {
        surface: hex(0x0f1117),
        surface_alt: hex(0x1a1d27),
        surface_dim: hex(0x242836),
        surface_hover: hex(0x242836),
        surface_raised: hex(0x2e3347),
        content: hex(0xe8eaf0),
        content_secondary: hex(0x9ba3b5),
        content_muted: hex(0x636d83),
        content_inverse: hex(0x0f1117),
        edge: hex(0x333a4d),
        edge_subtle: hex(0x272d3d),
        edge_strong: hex(0x4a5270),
        accent: hex(0x4c8dff),
        accent_hover: hex(0x6ba1ff),
        accent_alt: hex(0x38bdf8),
        success: hex(0x34d399),
        warning: hex(0xfbbf24),
        danger: hex(0xf87171),
        pending: hex(0xfb923c),
        key_bg: hex(0x262b3a),
        key_bg_hover: hex(0x323850),
        key_bg_active: hex(0x4c8dff),
        key_border: hex(0x3d4560),
        key_shadow: hex(0x0a0c12),
        key_label: hex(0xd4d8e3),
        key_sublabel: hex(0x7a839a),
        key_label_remap: hex(0xf7a948),
        key_label_simulated: hex(0xc084fc),
        key_bg_multi_selected: hex(0x3a6fcf),
        key_mask_bg: hex(0),
        key_bg_duplicate: hex(0),
        wire_row: hex(0),
        wire_col: hex(0xffbe4c),
        tab_bg_active: hex(0x4c8dff),
        tab_text: hex(0x8892a8),
        tab_text_active: hex(0xffffff),
        picker_bg: hex(0x1e2233),
        picker_item_bg: hex(0x282e40),
        picker_item_hover: hex(0x353d55),
        picker_item_text: hex(0xc5cbd8),
        picker_item_border: hex(0x363e54),
    }
}
