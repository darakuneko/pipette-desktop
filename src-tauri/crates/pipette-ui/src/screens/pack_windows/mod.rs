// SPDX-License-Identifier: GPL-2.0-or-later
//! The windows of the language packs, theme packs and key labels
//! (LanguagePacksModal.tsx, ThemePacksModal.tsx and KeyLabelsModal.tsx,
//! without the Hub). Anything on screen opens one with the functions here;
//! the root view draws it over the window.

mod hub_actions;
mod hub_tab;
mod missing;
mod rows;
mod window;

use std::collections::HashMap;

use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Entity, Global, IntoElement, Render, Subscription, Window, WindowId, div};

use crate::state::packs::PackKind;
use window::{Closed, PackWindow};

/// The pack window of one app window.
pub(super) struct Host {
    open: Option<(Entity<PackWindow>, Subscription)>,
    /// Whether the screen under it shows a keyboard.
    connected: bool,
}

#[derive(Default)]
struct Hosts(HashMap<WindowId, Entity<Host>>);

impl Global for Hosts {}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().children(self.open.as_ref().map(|(window, _)| window.clone()))
    }
}

fn host(window: &Window, cx: &mut App) -> Entity<Host> {
    let id = window.window_handle().window_id();
    if let Some(host) = cx.default_global::<Hosts>().0.get(&id) {
        return host.clone();
    }
    // Those of windows that are gone go.
    let live: Vec<WindowId> = cx.windows().iter().map(|window| window.window_id()).collect();
    cx.default_global::<Hosts>().0.retain(|id, _| live.contains(id));
    let host = cx.new(|_| Host { open: None, connected: false });
    cx.default_global::<Hosts>().0.insert(id, host.clone());
    host
}

/// The pack windows of the window that is being drawn. A window that is open
/// closes with the screen it was opened on: `connected` says which that is.
pub(super) fn overlay(connected: bool, window: &Window, cx: &mut App) -> Entity<Host> {
    let host = host(window, cx);
    host.update(cx, |host, cx| {
        if host.connected != connected {
            host.connected = connected;
            if host.open.take().is_some() {
                cx.notify();
            }
        }
    });
    host
}

fn open(kind: PackKind, window: &mut Window, cx: &mut App) {
    host(window, cx).update(cx, |host, cx| {
        let pack_window = cx.new(|cx| PackWindow::new(kind, window, cx));
        let closed = cx.subscribe(&pack_window, |host: &mut Host, _, _: &Closed, cx| {
            host.open = None;
            cx.notify();
        });
        host.open = Some((pack_window, closed));
        cx.notify();
    });
}

/// Opens the window of the language packs.
pub fn open_language_packs(window: &mut Window, cx: &mut App) {
    open(PackKind::Language, window, cx);
}

/// Opens the window of the theme packs.
pub fn open_theme_packs(window: &mut Window, cx: &mut App) {
    open(PackKind::Theme, window, cx);
}

/// Opens the window of the key labels.
pub fn open_key_labels(window: &mut Window, cx: &mut App) {
    open(PackKind::KeyLabels, window, cx);
}
