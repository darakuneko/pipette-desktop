// SPDX-License-Identifier: GPL-2.0-or-later
//! The app in headless windows, driving the real session on the virtual
//! keyboard in memory.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod analyze;
mod analyze_hub;
mod appearance;
mod dialogs;
mod favorite_hub;
mod favorites;
mod file_tab;
mod hub;
mod keymap;
mod keymap_apply;
mod layout_faults;
mod layout_hub;
mod layouts;
mod lifecycle;
mod lighting;
// The MCP bridge is asked on its Unix socket.
mod device_list;
#[cfg(unix)]
mod mcp;
mod migration;
mod os;
mod packs;
mod pending_writes;
mod popover;
mod preview;
mod qmk;
mod regressions;
mod resident;
// Asks the MCP server, over its Unix socket.
#[cfg(unix)]
mod restored;
mod rig;
mod states;
mod tester;
mod typing;
mod unlock;
mod view_matrix;
mod window;
mod wire;
