// SPDX-License-Identifier: GPL-2.0-or-later
//! The UI texts: one catalog for the whole app (a global), and a short call
//! for any view: `cx.t("common.close")`. A change of language redraws every
//! open window.

use gpui_kit::{App, Context, Global, SharedString, Subscription};

pub use pipette_i18n::{Arg, Args, Catalog};

struct Texts(Catalog);

impl Global for Texts {}

pub(crate) fn init(cx: &mut App) {
    cx.set_global(Texts(Catalog::english()));
}

/// Changes the language: built-in English, or English under a language pack
/// ([`Catalog::with_pack`]).
pub fn set_catalog(catalog: Catalog, cx: &mut App) {
    cx.set_global(Texts(catalog));
    cx.refresh_windows();
}

/// Calls `changed` when the language changes, for a view that keeps texts it
/// made.
pub fn observe_catalog<V: 'static>(
    cx: &mut Context<V>,
    changed: impl FnMut(&mut V, &mut Context<V>) + 'static,
) -> Subscription {
    cx.observe_global::<Texts>(changed)
}

/// The catalog in use.
pub fn catalog(cx: &App) -> &Catalog {
    &cx.global::<Texts>().0
}

/// Looks texts up in the catalog in use.
pub trait Translate {
    /// The message of `key`.
    fn t(&self, key: &str) -> SharedString {
        self.t_args(key, &Args::new())
    }

    /// The message of `key` with `args` in it.
    fn t_args(&self, key: &str, args: &Args) -> SharedString;
}

impl Translate for App {
    fn t_args(&self, key: &str, args: &Args) -> SharedString {
        catalog(self).t(key, args).into()
    }
}
