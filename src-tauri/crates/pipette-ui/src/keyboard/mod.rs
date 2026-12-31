// SPDX-License-Identifier: GPL-2.0-or-later
//! The keyboard drawing, the app's main canvas, and the keycode tiles of the
//! pickers.
//!
//! The owner keeps a [`KeyboardView`] entity, gives it [`KeyboardProps`], puts
//! [`keyboard`] in its element tree and subscribes to [`KeyboardEvent`]s. The
//! widget holds no app state: only what the pointer and the keyboard cursor
//! are doing, and its drawing caches.
//!
//! Sizes are those of the React widget: design pixels at the keymap scale,
//! times the UI zoom. The caches follow the keys, legends and scale (geometry),
//! the zoom and font (shaped legends) and the place in the window (paths);
//! colours are resolved as each frame is painted, so a theme change rebuilds
//! nothing.

mod cache;
mod canvas;
mod data;
mod draw;
mod fill;
mod flash;
mod heatmap;
mod keys;
mod labels;
mod legend;
mod paint;
mod palette;
mod pointer;
mod scene;
mod text;
mod tile;
mod view;
#[cfg(test)]
mod view_tests;

pub use data::{
    AuxButton, ClickModifiers, Flash, KeyMarks, KeyboardEvent, KeyboardOptions, KeyboardProps, Slot,
};
pub use fill::{
    EncoderFlags, Fill, KeyFlags, KeyStyle, LabelTone, Outline, Part, encoder_style, inverts_on_hue,
    key_style,
};
pub use flash::{FLASH_DURATION, FLASH_HOLD, flash_opacity};
pub use heatmap::{Heatmap, HeatmapCell};
pub use labels::{LabelRun, encoder_inner_rect, encoder_labels, key_labels, mask_inner_rect};
pub use legend::KeyLegend;
pub use palette::{
    CHART_CYAN_SERIES_COLOR, Hsl, PALETTE_MIN_T, chart_series_color, palette_color_from_intensity,
};
pub use pointer::DRAG_THRESHOLD_PX;
pub use scene::{Direction, Face, Hit, KeyShape, Scene, Wire, Wires};
pub use text::prime_turned_legends;
pub use tile::{KeycodeTile, TileEvent, TileHalf, TileHandler, TileState};
pub use view::{KeyboardView, RenderStats, keyboard};
