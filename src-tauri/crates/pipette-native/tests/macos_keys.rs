// SPDX-License-Identifier: GPL-2.0-or-later
//! The dead keys of named macOS layouts. The text input sources are read on
//! the main thread only, so this test runs without the test harness
//! (harness = false in Cargo.toml). Elsewhere it does nothing.
//!
//! It answers the listing cargo-nextest asks every test binary for, as
//! tests/macos_window.rs does.

const NAME: &str = "macos_keys";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--list") {
        if cfg!(target_os = "macos") && !args.iter().any(|arg| arg == "--ignored") {
            println!("{NAME}: test");
        }
        return;
    }
    run();
}

#[cfg(target_os = "macos")]
fn run() {
    use pipette_native::layout_has_dead_key;

    const US: &str = "com.apple.keylayout.US";
    const FRENCH: &str = "com.apple.keylayout.French";
    // Virtual key codes, by the place of the key on a US board.
    const E: u16 = 14;
    const U: u16 = 32;
    const BRACKET_LEFT: u16 = 33;

    for (layout, key, shift, option, dead) in [
        (US, E, false, true, true),
        (US, U, false, true, true),
        (US, E, false, false, false),
        (US, E, true, false, false),
        (US, BRACKET_LEFT, false, false, false),
        (FRENCH, BRACKET_LEFT, false, false, true),
        (FRENCH, BRACKET_LEFT, true, false, true),
        (FRENCH, E, false, false, false),
    ] {
        assert_eq!(
            layout_has_dead_key(layout, key, shift, option),
            Some(dead),
            "{layout} key {key} shift {shift} option {option}"
        );
    }
    println!("{NAME}: ok");
}

#[cfg(not(target_os = "macos"))]
fn run() {}
