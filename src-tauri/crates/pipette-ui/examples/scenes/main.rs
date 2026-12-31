// SPDX-License-Identifier: GPL-2.0-or-later
//! The app on a keyboard in memory that shows what the program on the plain
//! virtual keyboard does not, for the screenshot script. `PIPETTE_SCENE`
//! picks it: `layout` (a keyboard with layout options), `protocol` (firmware
//! that is too old), `error` (a keyboard that cannot be opened),
//! `connecting` (one that answers slowly), `tester` (keys held, for the Key
//! Tester) or `unrestored` (a keyboard pulled out while a layout is loaded). It needs `PIPETTE_USER_DATA_DIR`,
//! as the program does.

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
use pipette_ui::state::{self, Backend, BackendDeps, app_state};

/// A keyboard definition with layout options.
const WITH_OPTIONS: &str = include_str!("../../../../../e2e-tauri/fixtures/e2e_test_001.json");

struct NoTray;

impl TrayPort for NoTray {
    fn show(&mut self, _: u64, _: &TrayStatus) {}

    fn update(&mut self, _: &TrayStatus) {}

    fn remove(&mut self) {}
}

fn main() {
    let user_data = require_user_data_dir(std::env::var_os(USER_DATA_DIR_VAR)).expect("a userData directory");
    let scene = std::env::var("PIPETTE_SCENE").expect("PIPETTE_SCENE");
    let lock = UserDataLock::take(&user_data).expect("the directory is free");
    let config = Arc::new(AppConfigStore::open(&user_data));
    let plug = wire::Plug::new();
    match scene.as_str() {
        "protocol" => plug.set_fault(wire::Fault::OldProtocol),
        "error" => plug.set_fault(wire::Fault::NoOpen),
        "connecting" => plug.set_delay(Duration::from_millis(150)),
        "tester" => {
            plug.hold_unlock_keys();
            plug.press(2, 3);
        }
        "unrestored" => {
            plug.hold_unlock_keys();
            // After the one key the script assigns, in the middle of the load.
            plug.unplug_after(5);
        }
        _ => {}
    }
    let hid = wire::service(&plug);
    let (backend, inbound) =
        Backend::start(BackendDeps { user_data, lock, config, hid }).expect("the backend starts");
    // The script ends a scene with SIGTERM, which then quits as the program does.
    backend.listen_for_termination();
    let os = OsHooks { tray: Box::new(NoTray), autostart: Box::new(|_| {}) };
    gpui_kit::application().with_assets(Assets).run(move |cx| {
        pipette_ui::app::init(cx);
        state::init(backend, inbound, os, cx);
        state::open_first_window(cx);
        if scene == "layout" {
            drop(app_state(cx).session.read(cx).handle().open_dummy(WITH_OPTIONS.to_owned()));
        }
    });
}
