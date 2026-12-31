// SPDX-License-Identifier: GPL-2.0-or-later
//! The app in headless windows, driving the real session on the virtual
//! keyboard in memory.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod appearance;
mod dialogs;
mod keymap;
mod layout_faults;
mod layouts;
mod lifecycle;
mod os;
mod popover;
mod preview;
mod regressions;
mod resident;
mod rig;
mod states;
mod unlock;
mod view_matrix;
mod window;
mod wire;
