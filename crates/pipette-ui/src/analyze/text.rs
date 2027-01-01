// SPDX-License-Identifier: GPL-2.0-or-later
//! Texts of the catalog outside a window, where models are built.

use gpui_kit::SharedString;
use pipette_i18n::{Args, Catalog};

pub fn t(catalog: &Catalog, key: &str) -> SharedString {
    catalog.t(key, &Args::new()).into()
}
