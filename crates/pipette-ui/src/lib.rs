// SPDX-License-Identifier: GPL-2.0-or-later
//! The Pipette desktop interface on GPUI: the foundation every screen is
//! built from.
//!
//! - [`app`]: setting up the application and opening windows;
//! - [`theme`]: the colour tokens, theme packs and light / dark;
//! - [`i18n`]: the UI texts;
//! - [`metrics`] and [`zoom`]: sizes in rem and the UI zoom;
//! - [`components`]: the controls;
//! - [`keyboard`]: the keyboard widget and keycode tiles;
//! - [`picker`]: the keycode picker, its popover and dialog parts;
//! - [`editors`]: the editors of the keyboard's dynamic entries;
//! - [`shell`]: the window's frame and status bar;
//! - [`assets`]: the icons;
//! - [`state`]: the app's state, which holds no window, and its start and
//!   quit;
//! - [`screens`]: what the window shows;
//! - [`windows_resource`]: the Windows program's icon and version information.
//!
//! # Redrawing
//!
//! GPUI draws a window from its root: a view that changes (a hover style, a
//! bubble opening, a sliding toggle) is rendered again with every view above
//! it, and every other view that is not cached. Make each heavy pane (the
//! keymap, a picker, a long list) a view of its own and draw it with
//! [`components::cached_view`], so that it is rendered again only when it
//! changes and a screen reader still finds what is in it, and
//! draw the shared [`components::HoverBubble`] outside it. The spinner turns
//! without any view being rendered.

pub mod analyze;
pub mod app;
pub mod assets;
pub mod components;
pub mod data;
pub mod data_dir;
pub mod editors;
pub mod i18n;
#[cfg(target_os = "linux")]
pub mod inherited_env;
pub mod keyboard;
pub mod metrics;
pub mod pdf;
pub mod picker;
mod rows;
pub mod screens;
pub mod settings;
pub mod shell;
pub mod state;
pub mod theme;
mod title_bar;
pub mod typing_test;
pub mod windows_resource;
pub mod zoom;
