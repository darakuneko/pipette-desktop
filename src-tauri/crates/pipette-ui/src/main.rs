// SPDX-License-Identifier: GPL-2.0-or-later
//! The Pipette desktop program.

// A release build must not open a console next to the window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::process::ExitCode;

use pipette_ui::data_dir::{USER_DATA_DIR_VAR, require_user_data_dir};
use pipette_ui::state::start;

fn main() -> ExitCode {
    match require_user_data_dir(std::env::var_os(USER_DATA_DIR_VAR)) {
        Ok(user_data) => start::run(user_data),
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
