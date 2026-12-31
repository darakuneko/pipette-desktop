// SPDX-License-Identifier: GPL-2.0-or-later
//! What the window shows. The views read the app's state ([`crate::state`])
//! and send it commands.

mod analyze;
mod banners;
mod connecting;
mod device_selector;
mod file_prompts;
mod ja_removed;
mod keymap;
mod lock_confirm;
mod mcp;
mod missing_label;
mod pack_windows;
pub(crate) mod post_row;
mod quitting;
mod root;
mod settings_windows;
mod spinner;
mod status_bar;
mod tracked;
mod typing;
mod typing_record;
mod unlock;
mod update_window;
mod upload_confirm;

pub use keymap::KeymapPane;
pub use pack_windows::{open_key_labels, open_language_packs, open_theme_packs};
pub use root::RootView;
