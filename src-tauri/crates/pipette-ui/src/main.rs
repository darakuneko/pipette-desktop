// SPDX-License-Identifier: GPL-2.0-or-later
//! The Pipette desktop program.

// A release build must not open a console next to the window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::process::ExitCode;

use pipette_ui::data_dir::user_data_dir;
use pipette_ui::state::start;

fn main() -> ExitCode {
    // Before any thread: an AppImage may have been started by the one it
    // replaces.
    #[cfg(target_os = "linux")]
    pipette_ui::inherited_env::leave_other_appimages();
    match user_data_dir() {
        Ok(user_data) => start::run(user_data),
        Err(err) => {
            eprintln!("Pipette can't start: {err}");
            ExitCode::FAILURE
        }
    }
}
