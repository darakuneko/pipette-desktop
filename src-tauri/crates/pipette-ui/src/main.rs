// SPDX-License-Identifier: GPL-2.0-or-later
//! The Pipette desktop program.

use std::process::ExitCode;

use gpui_kit::{AppContext as _, TaskExt as _};
use pipette_ui::data_dir::{USER_DATA_DIR_VAR, require_user_data_dir};
use pipette_ui::{app, assets::Assets, trial::Trial};

fn main() -> ExitCode {
    if let Err(message) = require_user_data_dir(std::env::var_os(USER_DATA_DIR_VAR)) {
        eprintln!("{message}");
        return ExitCode::FAILURE;
    }
    let autoconnect = std::env::var_os("TRIAL_AUTOCONNECT").is_some();
    gpui_kit::application().with_assets(Assets).run(move |cx| {
        app::init(cx);
        app::open_window(app::window_options(cx), cx, move |window, cx| {
            cx.new(|cx| {
                let mut trial = Trial::new(window, cx);
                if autoconnect {
                    trial.connect(cx);
                }
                trial
            })
        })
        .detach_and_log_err(cx);
    });
    ExitCode::SUCCESS
}
