// SPDX-License-Identifier: GPL-2.0-or-later
//! The PDF exports and their thumbnail. Nothing here needs a window: the
//! keymap screen, the Data window and the MCP tool give it a keyboard or a
//! saved layout and take the file's bytes. The pages are, command for command,
//! those recorded once from the earlier app (tests/pdf.rs holds them).

mod canvas;
mod card;
mod card_text;
mod keymap;
mod keys;
mod layout;
mod metrics;
mod raster;
mod sheet;
mod summary;
mod write;

pub use canvas::Document;
pub use card::analyze_card;
pub use keymap::keymap;
pub use layout::{LayoutSheet, layout_all, layout_current};
pub use raster::ThumbnailError;
pub use sheet::{KeymapSheet, SheetError};

use pipette_stats::LocalZone;

/// The time of now as the footers write it, `YYYY-MM-DD HH:MM` here.
pub fn stamp_now() -> String {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let ms = since.map_or(0., |d| d.as_secs_f64() * 1000.);
    LocalZone::system().parts(ms).map_or_else(String::new, |p| {
        format!("{}-{:02}-{:02} {:02}:{:02}", p.year, p.month, p.day, p.hour, p.minute)
    })
}
