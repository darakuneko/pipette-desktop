// SPDX-License-Identifier: GPL-2.0-or-later
//! The macOS application menu, as the Tauri app's (src-tauri/src/app_menu.rs):
//! the app menu (About, Hide, Hide Others, Show All, Quit) and an Edit menu
//! (Undo, Redo, Cut, Copy, Paste, Select All), with their usual shortcuts.
//! Quit runs the quit sequence, as every way out does. Only macOS shows the
//! menu; the labels are English, as the Tauri app's.
//!
//! The Edit items are the text fields' actions, so they act on the focused
//! field. A ⌘ shortcut reaches the window before the menu: the keymap editor
//! takes ⌘Z / ⌘⇧Z outside text fields.

use gpui_kit::component::input::{Copy, Cut, Paste, Redo, SelectAll, Undo};
use gpui_kit::{App, KeyBinding, Menu, MenuItem, OsAction, actions};

use crate::app::APP_TITLE;

actions!(app_menu, [About, Hide, HideOthers, ShowAll, Quit]);

/// The menus, in order.
fn menus() -> Vec<Menu> {
    let menu = |name: &'static str, items: Vec<MenuItem>| Menu { name: name.into(), items, disabled: false };
    vec![
        // macOS titles the first menu with the app's name.
        menu(
            APP_TITLE,
            vec![
                MenuItem::action(format!("About {APP_TITLE}"), About),
                MenuItem::separator(),
                MenuItem::action(format!("Hide {APP_TITLE}"), Hide),
                MenuItem::action("Hide Others", HideOthers),
                MenuItem::action("Show All", ShowAll),
                MenuItem::separator(),
                MenuItem::action(format!("Quit {APP_TITLE}"), Quit),
            ],
        ),
        menu(
            "Edit",
            vec![
                MenuItem::os_action("Undo", Undo, OsAction::Undo),
                MenuItem::os_action("Redo", Redo, OsAction::Redo),
                MenuItem::separator(),
                MenuItem::os_action("Cut", Cut, OsAction::Cut),
                MenuItem::os_action("Copy", Copy, OsAction::Copy),
                MenuItem::os_action("Paste", Paste, OsAction::Paste),
                MenuItem::os_action("Select All", SelectAll, OsAction::SelectAll),
            ],
        ),
    ]
}

/// Sets the menu, its shortcuts and what its own items do. The menu shows the
/// shortcuts bound here, so they are bound first.
pub fn install(cx: &mut App) {
    cx.on_action(|_: &About, _| {
        if let Err(err) = show_about() {
            log::warn!("the About panel could not be shown: {err}");
        }
    });
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &Quit, cx| super::request_quit(cx));
    cx.bind_keys([
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("cmd-alt-h", HideOthers, None),
        KeyBinding::new("cmd-q", Quit, None),
    ]);
    cx.set_menus(menus());
}

#[cfg(target_os = "macos")]
fn show_about() -> Result<(), pipette_native::Error> {
    pipette_native::show_about_panel()
}

/// Only macOS has the menu.
#[cfg(not(target_os = "macos"))]
fn show_about() -> Result<(), &'static str> {
    Err("there is no About panel here")
}
