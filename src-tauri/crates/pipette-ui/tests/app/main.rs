// SPDX-License-Identifier: GPL-2.0-or-later
//! The app in headless windows, driving the real session on the virtual
//! keyboard in memory.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod analyze;
mod appearance;
mod dialogs;
mod favorite_hub;
mod favorites;
mod hub;
mod keymap;
mod layout_faults;
mod layouts;
mod lifecycle;
mod lighting;
// The MCP bridge is asked on its Unix socket.
#[cfg(unix)]
mod mcp;
mod os;
mod packs;
mod popover;
mod preview;
mod qmk;
mod regressions;
mod resident;
mod rig;
mod states;
mod tester;
mod typing;
mod unlock;
mod view_matrix;
mod window;
mod wire;
