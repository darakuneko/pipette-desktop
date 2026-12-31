// SPDX-License-Identifier: GPL-2.0-or-later
//! The app on the virtual keyboard with its matrix in the hands of a script,
//! to see the typing test, Record and the typing view work in the program.
//!
//! The unlock keys are held until the keyboard is unlocked. Then each line
//! added to the file `PIPETTE_KEYS` names, `down <row> <col>` or
//! `up <row> <col>`, presses or releases a key. A file `PIPETTE_TEXT` names
//! is imported as a typing test text first, so that the script knows the
//! words. It needs `PIPETTE_USER_DATA_DIR`, as the program does.

#![allow(clippy::unwrap_used, clippy::expect_used)]

#[path = "../../tests/app/wire.rs"]
#[allow(dead_code)]
mod wire;

use std::sync::Arc;
use std::time::Duration;

use pipette_app_config::AppConfigStore;
use pipette_services::owner::UserDataLock;
use pipette_ui::assets::Assets;
use pipette_ui::data_dir::{USER_DATA_DIR_VAR, require_user_data_dir};
use pipette_ui::state::os::{OsHooks, TrayPort};
use pipette_ui::state::tray::status::TrayStatus;
use pipette_ui::state::{self, Backend, BackendDeps};

/// Prints what the tray would show.
struct PrintTray;

impl TrayPort for PrintTray {
    fn show(&mut self, _: u64, _: &TrayStatus) {}

    fn update(&mut self, status: &TrayStatus) {
        println!("TRAY recording={} count={}", status.recording, status.count);
    }

    fn remove(&mut self) {}
}

fn play(plug: &wire::Plug, keys: &std::path::Path) {
    plug.hold_unlock_keys();
    while !plug.unlocked() {
        std::thread::sleep(Duration::from_millis(50));
    }
    plug.release(0, 0);
    plug.release(0, 1);
    let mut done = 0;
    loop {
        std::thread::sleep(Duration::from_millis(10));
        let text = std::fs::read_to_string(keys).unwrap_or_default();
        for line in text.lines().skip(done) {
            done += 1;
            let mut words = line.split_whitespace();
            let (action, row, col) = (words.next(), words.next(), words.next());
            let (Some(Ok(row)), Some(Ok(col))) = (row.map(str::parse), col.map(str::parse)) else { continue };
            match action {
                Some("down") => plug.press(row, col),
                Some("up") => plug.release(row, col),
                _ => {}
            }
        }
    }
}

fn main() {
    let user_data = require_user_data_dir(std::env::var_os(USER_DATA_DIR_VAR)).expect("a userData directory");
    let keys = std::path::PathBuf::from(std::env::var_os("PIPETTE_KEYS").expect("PIPETTE_KEYS"));
    let lock = UserDataLock::take(&user_data).expect("the directory is free");
    let config = Arc::new(AppConfigStore::open(&user_data));
    let plug = wire::Plug::new();
    let hid = wire::service(&plug);
    let (backend, inbound) =
        Backend::start(BackendDeps { user_data, lock, config, hid }).expect("the backend starts");
    backend.listen_for_termination();
    if let Some(text) = std::env::var_os("PIPETTE_TEXT") {
        let services = &backend.services;
        services
            .typing_texts
            .import_file(&services.stores, std::path::Path::new(&text))
            .expect("the text is imported");
    }
    std::thread::spawn(move || play(&plug, &keys));
    let os = OsHooks {
        tray: Box::new(PrintTray),
        autostart: Box::new(|_| {}),
        visibility: std::rc::Rc::new(|_| None),
        leaves_full_screen_to_hide: false,
    };
    gpui_kit::application().with_assets(Assets).run(move |cx| {
        pipette_ui::app::init(cx);
        state::init(backend, inbound, os, cx);
        state::open_first_window(cx);
    });
}
