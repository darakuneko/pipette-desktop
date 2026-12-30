// SPDX-License-Identifier: GPL-2.0-or-later
//! The colours of one key or encoder direction from its state, as KeyWidget
//! and EncoderWidget resolve them.

use gpui_kit::Rgba;

use super::luminance::{inverts_on_hue, should_invert_text};
use super::palette::Hsl;
use crate::theme::color::{hex, parse_css_color};
use crate::theme::{ColorScheme, Palette};

/// The fill of a key that was pressed at least once: a fixed colour, the same
/// in every theme.
const EVER_PRESSED: u32 = 0xccffcc;

/// What a face is filled with.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Fill {
    #[default]
    Key,
    Hover,
    /// The inner rectangle of a tap/hold key.
    Mask,
    Selected,
    Highlighted,
    MultiSelected,
    Pressed,
    EverPressed,
    /// Two keys on one effective matrix position (View Matrix).
    Duplicate,
    /// A colour of the heatmap ramp, or one built like it.
    Hsl(Hsl),
    /// Any other colour. Its label is never inverted.
    Color(Rgba),
}

impl Fill {
    /// The fill a CSS value names, as the renderer passes custom fills.
    pub fn from_css(value: &str) -> Option<Self> {
        if let Some(hsl) = Hsl::parse(value) {
            return Some(Self::Hsl(hsl));
        }
        let named = [
            Self::Key,
            Self::Hover,
            Self::Mask,
            Self::Selected,
            Self::Highlighted,
            Self::MultiSelected,
            Self::Pressed,
            Self::EverPressed,
            Self::Duplicate,
        ];
        named
            .into_iter()
            .find(|fill| fill.token() == Some(value))
            .or_else(|| parse_css_color(value).map(Self::Color))
    }

    /// The CSS value the renderer uses for a named fill.
    pub fn token(self) -> Option<&'static str> {
        Some(match self {
            Self::Key => "var(--key-bg)",
            Self::Hover => "var(--key-bg-hover)",
            Self::Mask => "var(--key-mask-bg)",
            Self::Selected => "var(--key-bg-active)",
            Self::Highlighted => "var(--accent-alt)",
            Self::MultiSelected => "var(--key-bg-multi-selected)",
            Self::Pressed => "var(--success)",
            Self::EverPressed => "#ccffcc",
            Self::Duplicate => "var(--key-bg-duplicate)",
            Self::Hsl(_) | Self::Color(_) => return None,
        })
    }

    /// Whether the label on this fill takes the inverse colour.
    pub fn inverts_label(self, scheme: ColorScheme) -> bool {
        match self {
            Self::Hsl(hsl) => inverts_on_hue(hsl.hue, scheme),
            _ => self.token().is_some_and(|token| should_invert_text(token, scheme)),
        }
    }

    pub fn color(self, palette: &Palette) -> Rgba {
        match self {
            Self::Key => palette.key_bg,
            Self::Hover => palette.key_bg_hover,
            Self::Mask => palette.key_mask_bg,
            Self::Selected => palette.key_bg_active,
            Self::Highlighted => palette.accent_alt,
            Self::MultiSelected => palette.key_bg_multi_selected,
            Self::Pressed => palette.success,
            Self::EverPressed => hex(EVER_PRESSED),
            Self::Duplicate => palette.key_bg_duplicate,
            Self::Hsl(hsl) => hsl.to_rgba(),
            Self::Color(color) => color,
        }
    }
}

/// The colour of an outline.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Outline {
    #[default]
    Border,
    Selected,
    MultiSelected,
}

impl Outline {
    pub fn color(self, palette: &Palette) -> Rgba {
        match self {
            Self::Border => palette.key_border,
            Self::Selected => palette.key_bg_active,
            Self::MultiSelected => palette.key_bg_multi_selected,
        }
    }

    /// The stroke width in design pixels.
    pub fn width(self) -> f32 {
        match self {
            Self::Border => 1.,
            Self::Selected | Self::MultiSelected => 2.,
        }
    }
}

/// The colour of a legend.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LabelTone {
    #[default]
    Label,
    Inverted,
    /// The legend of an active key label layout (actual or simulated, as the
    /// palette says).
    Remap,
}

impl LabelTone {
    pub fn color(self, palette: &Palette) -> Rgba {
        match self {
            Self::Label => palette.key_label,
            Self::Inverted => palette.content_inverse,
            Self::Remap => palette.key_label_remap,
        }
    }

    fn of(inverted: bool, remapped: bool) -> Self {
        match (inverted, remapped) {
            (true, _) => Self::Inverted,
            (false, true) => Self::Remap,
            (false, false) => Self::Label,
        }
    }
}

/// The half of a tap/hold key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Outer,
    Inner,
}

/// The state of a key.
#[derive(Clone, Copy, Debug)]
pub struct KeyFlags {
    pub masked: bool,
    pub pressed: bool,
    pub selected: bool,
    /// The selection is on the inner rectangle.
    pub selected_mask_part: bool,
    /// Whether a selected key takes the selected fill, not only its outline.
    pub selected_fill: bool,
    pub multi_selected: bool,
    pub highlighted: bool,
    pub ever_pressed: bool,
    pub flashed: bool,
    pub remapped: bool,
    /// The part under the pointer, for the fill that follows the pointer.
    pub hover: Option<Part>,
    pub heatmap_outer: Option<Hsl>,
    pub heatmap_inner: Option<Hsl>,
    pub custom: Option<Fill>,
}

impl Default for KeyFlags {
    fn default() -> Self {
        Self {
            masked: false,
            pressed: false,
            selected: false,
            selected_mask_part: false,
            selected_fill: true,
            multi_selected: false,
            highlighted: false,
            ever_pressed: false,
            flashed: false,
            remapped: false,
            hover: None,
            heatmap_outer: None,
            heatmap_inner: None,
            custom: None,
        }
    }
}

/// The colours of a key or encoder direction.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KeyStyle {
    pub fill: Fill,
    pub outline: Outline,
    /// The legend of the key, or of the hold part of a tap/hold key.
    pub label: LabelTone,
    pub inner_fill: Fill,
    pub inner_outline: Outline,
    pub inner_label: LabelTone,
}

/// The fill priority: pressed, selected, multi-selected, highlighted, ever
/// pressed, hover, heatmap, custom, default. The changed-key flash is painted
/// over the fill, not part of it.
pub fn key_style(flags: &KeyFlags, scheme: ColorScheme) -> KeyStyle {
    let inner_selected = flags.selected && flags.selected_mask_part && flags.masked;
    let fill = if flags.pressed {
        Fill::Pressed
    } else if flags.selected && !inner_selected && flags.selected_fill {
        Fill::Selected
    } else if flags.multi_selected {
        Fill::MultiSelected
    } else if flags.highlighted {
        Fill::Highlighted
    } else if flags.ever_pressed {
        Fill::EverPressed
    } else if flags.masked && flags.hover == Some(Part::Outer) {
        Fill::Hover
    } else if let Some(heat) = flags.heatmap_outer {
        Fill::Hsl(heat)
    } else {
        flags.custom.unwrap_or_default()
    };
    let outline = if flags.selected && !inner_selected {
        Outline::Selected
    } else if flags.multi_selected {
        Outline::MultiSelected
    } else {
        Outline::Border
    };
    // Under the flash the label sits on the flash colour.
    let labelled = if flags.flashed { Fill::Selected } else { fill };
    let inner_fill = if flags.hover == Some(Part::Inner) {
        Fill::Hover
    } else {
        flags.heatmap_inner.map_or(Fill::Mask, Fill::Hsl)
    };
    KeyStyle {
        fill,
        outline,
        label: LabelTone::of(labelled.inverts_label(scheme), flags.remapped),
        inner_fill,
        inner_outline: if inner_selected { Outline::Selected } else { Outline::Border },
        inner_label: LabelTone::of(inner_fill.inverts_label(scheme), flags.remapped),
    }
}

/// The state of an encoder direction.
#[derive(Clone, Copy, Debug, Default)]
pub struct EncoderFlags {
    pub masked: bool,
    pub selected: bool,
    pub selected_mask_part: bool,
    pub remapped: bool,
}

/// Encoders know selection and the remap tint only; the inner legend keeps
/// the default colour.
pub fn encoder_style(flags: &EncoderFlags) -> KeyStyle {
    let inner_selected = flags.selected && flags.selected_mask_part && flags.masked;
    let outer_selected = flags.selected && !inner_selected;
    KeyStyle {
        fill: if outer_selected { Fill::Selected } else { Fill::Key },
        outline: if outer_selected { Outline::Selected } else { Outline::Border },
        label: LabelTone::of(outer_selected, flags.remapped),
        inner_fill: Fill::Mask,
        inner_outline: if inner_selected { Outline::Selected } else { Outline::Border },
        inner_label: LabelTone::Label,
    }
}
