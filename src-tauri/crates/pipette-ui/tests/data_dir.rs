// SPDX-License-Identifier: GPL-2.0-or-later
//! The program refuses to start without its data directory.

use std::process::Command;

#[test]
fn the_program_refuses_to_start_without_a_data_directory() {
    for value in [None, Some("")] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_pipette-ui"));
        // No display either: a program that got past the check could not open
        // a window on the desktop this test runs in.
        command.env_remove("DISPLAY").env_remove("WAYLAND_DISPLAY").env_remove("WAYLAND_SOCKET");
        command.env_remove("PIPETTE_USER_DATA_DIR");
        if let Some(value) = value {
            command.env("PIPETTE_USER_DATA_DIR", value);
        }
        let output = command.output().expect("the program runs");
        assert_eq!(output.status.code(), Some(1), "{value:?}");
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(error.contains("PIPETTE_USER_DATA_DIR is not set"), "{error}");
    }
}
