// SPDX-License-Identifier: GPL-2.0-or-later
//! Shorthands for catalog lookups.

use pipette_i18n::{Arg, Args, Catalog};

/// `t(key)`.
pub(crate) fn tr(catalog: &Catalog, key: &str) -> String {
    catalog.t(key, &Args::new())
}

/// `t(key, { ... })`.
pub(crate) fn tr_with<const N: usize>(catalog: &Catalog, key: &str, args: [(&str, Arg); N]) -> String {
    let args = args.into_iter().fold(Args::new(), |args, (name, value)| args.with(name, value));
    catalog.t(key, &args)
}
