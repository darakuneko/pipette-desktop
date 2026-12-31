// SPDX-License-Identifier: GPL-2.0-or-later
//! The sizes of the design system: the renderer's
//! Tailwind scale and the `@theme` block of src/renderer/style.css.
//!
//! Every size is in rem, 16px of the design at 100% UI zoom, so the zoom
//! works by changing the window's rem size alone (see [`crate::zoom`]).

use gpui_kit::{BoxShadow, Pixels, Rems, Rgba, Window, point};

/// Pixels per rem at 100% zoom.
pub const REM_PX: f32 = 16.;

/// `px` design pixels.
pub const fn rem(px: f32) -> Rems {
    Rems(px / REM_PX)
}

/// The Tailwind spacing scale: `space(2.5)` is what `px-2.5` sets.
pub const fn space(steps: f32) -> Rems {
    rem(steps * 4.)
}

/// `px` design pixels as window pixels at the window's zoom.
pub fn to_pixels(px: f32, window: &Window) -> Pixels {
    rem(px).to_pixels(window.rem_size())
}

/// The base unit of the spacing tokens.
pub const SPACE_XS: Rems = rem(4.);
pub const SPACE_SM: Rems = rem(8.);
pub const SPACE_MD: Rems = rem(16.);
pub const SPACE_LG: Rems = rem(24.);
pub const SPACE_XL: Rems = rem(32.);

// Type scale: the size and, where the class sets one, the line height.
pub const TEXT_3XS: Rems = rem(9.);
pub const TEXT_2XS: Rems = rem(10.);
pub const TEXT_XS: Rems = rem(12.);
pub const LINE_XS: Rems = rem(16.);
pub const TEXT_SM: Rems = rem(14.);
pub const LINE_SM: Rems = rem(20.);
pub const TEXT_HEADING_MD: Rems = rem(15.);
pub const TEXT_BASE: Rems = rem(16.);
pub const LINE_BASE: Rems = rem(24.);
pub const TEXT_LG: Rems = rem(18.);
pub const LINE_LG: Rems = rem(28.);
pub const TEXT_XL: Rems = rem(20.);
pub const LINE_XL: Rems = rem(28.);

// Corner radii.
pub const RADIUS_PX: f32 = 4.;
pub const RADIUS_LG_PX: f32 = 8.;
/// `rounded`: buttons, inputs, badges.
pub const RADIUS: Rems = rem(RADIUS_PX);
/// `rounded-md`: cards, select controls.
pub const RADIUS_MD: Rems = rem(6.);
/// `rounded-lg`: popovers, medium panels.
pub const RADIUS_LG: Rems = rem(RADIUS_LG_PX);
/// `rounded-xl`: floating picker panels.
pub const RADIUS_XL: Rems = rem(12.);
/// `rounded-2xl`: large modals.
pub const RADIUS_2XL: Rems = rem(16.);

// Icon sizes.
pub const ICON_XS: Rems = rem(12.);
pub const ICON_SM: Rems = rem(14.);
pub const ICON_MD: Rems = rem(16.);
pub const ICON_XL: Rems = rem(18.);
pub const ICON_LG: Rems = rem(20.);

/// A keycode button cell.
pub const KEY_SIZE: Rems = rem(44.);

// Modal widths.
pub const MODAL_SM: Rems = rem(440.);
pub const MODAL_TYPING: Rems = rem(480.);
pub const MODAL_APP: Rems = rem(500.);
pub const MODAL_NOTIFY: Rems = rem(560.);
pub const MODAL_MD: Rems = rem(600.);
pub const MODAL_GOAL: Rems = rem(720.);
pub const MODAL_LG: Rems = rem(760.);
pub const MODAL_DATA: Rems = rem(860.);
pub const MODAL_WIDE: Rems = rem(900.);
pub const MODAL_XL: Rems = rem(960.);
pub const MODAL_EDITOR: Rems = rem(1050.);
pub const MODAL_2XL: Rems = rem(1200.);
pub const MODAL_3XL: Rems = rem(1300.);
pub const MACRO_EDITOR_WIDTH: Rems = rem(456.);
pub const DATA_SIDEBAR_WIDTH: Rems = rem(220.);
/// The colour picker (`15rem`).
pub const COLOR_PICKER_WIDTH: Rems = rem(240.);

// Modal heights, as fractions of the window's height.
pub const MODAL_HEIGHT_70VH: f32 = 0.7;
pub const MODAL_HEIGHT_80VH: f32 = 0.8;
pub const MODAL_HEIGHT_85VH: f32 = 0.85;
pub const MODAL_HEIGHT_90VH: f32 = 0.9;
/// The data modal is this high at most, and no more than 80% of the window.
pub const MODAL_DATA_MAX_HEIGHT: Rems = rem(720.);
/// The settings modal is this high at most, and no more than 90% of the window.
pub const MODAL_SETTINGS_MAX_HEIGHT: Rems = rem(900.);

// Tooltip contract.
pub const TOOLTIP_DELAY_MS: u64 = 300;
pub const TOOLTIP_OFFSET_PX: f32 = 8.;
pub const VIEWPORT_MARGIN_PX: f32 = 8.;
/// `max-w-sm`.
pub const TOOLTIP_MAX_WIDTH: Rems = rem(384.);
/// `max-w-xs`.
pub const TOOLTIP_NARROW_WIDTH: Rems = rem(320.);

/// The dimmed layer behind a modal (`bg-black/50`).
pub fn backdrop() -> Rgba {
    Rgba { r: 0., g: 0., b: 0., a: 0.5 }
}

/// Tailwind's `shadow-md`, `shadow-lg` and `shadow-xl`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Elevation {
    Tooltip,
    Dropdown,
    Modal,
}

impl Elevation {
    pub fn shadows(self, window: &Window) -> Vec<BoxShadow> {
        // (y offset, blur, spread) in design pixels, each at 10% black.
        let layers: [(f32, f32, f32); 2] = match self {
            Self::Tooltip => [(4., 6., -1.), (2., 4., -2.)],
            Self::Dropdown => [(10., 15., -3.), (4., 6., -4.)],
            Self::Modal => [(20., 25., -5.), (8., 10., -6.)],
        };
        layers
            .into_iter()
            .map(|(y, blur, spread)| BoxShadow {
                color: Rgba { r: 0., g: 0., b: 0., a: 0.1 }.into(),
                offset: point(to_pixels(0., window), to_pixels(y, window)),
                blur_radius: to_pixels(blur, window),
                spread_radius: to_pixels(spread, window),
                inset: false,
            })
            .collect()
    }
}
