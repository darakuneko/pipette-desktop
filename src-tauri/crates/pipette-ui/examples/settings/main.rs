// SPDX-License-Identifier: GPL-2.0-or-later
//! The Settings window and the notice and update windows with made-up state,
//! for their screenshots. `--scene tools|data|signed-out|changing|locked|
//! notification|about|notice|update|failed`, `--theme light|dark`,
//! `--zoom <percent>`.

use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyView, Bounds, Context, IntoElement, Render, Window, WindowBounds, WindowOptions, div, point, px, size,
};
use pipette_app_config::Object;
use pipette_notification::AppNotification;
use pipette_ui::app;
use pipette_ui::assets::Assets;
use pipette_ui::settings::model::{Features, McpStatus, ToolsConfig};
use pipette_ui::settings::notices::{self, NoticeDialog, UpdateDialog, UpdateError, UpdatePrompt};
use pipette_ui::settings::sync::{
    ChangeStatus, ChangeStep, DriveLock, LastResult, StoredPassword, SyncData, SyncState,
};
use pipette_ui::settings::{Notices, SettingsDialog, SettingsProps, SettingsTab};
use pipette_ui::theme::{self, ActivePalette as _, ColorScheme, ThemeSelection};
use pipette_ui::zoom;

const SIZE: (f32, f32) = (1440., 1024.);

struct Example {
    dialog: AnyView,
}

impl Render for Example {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().bg(cx.palette().surface).child(self.dialog.clone())
    }
}

fn sync_data(scene: &str) -> SyncData {
    let mut data = SyncData {
        authenticated: true,
        password: StoredPassword::Readable,
        has_remote_password: Some(true),
        state: SyncState::Synced,
        last_result: Some(LastResult {
            seq: 1,
            time: Some("2026-12-30 21:04:11".to_owned()),
            ..LastResult::default()
        }),
        auto_sync: true,
        ..SyncData::default()
    };
    match scene {
        "signed-out" => {
            data = SyncData { readiness: Some("unauthenticated"), ..SyncData::default() };
        }
        "changing" => {
            data.state = SyncState::Error;
            data.change = ChangeStatus::InProgress {
                to_new: true,
                step: ChangeStep::Reencrypting,
                lock_lost: false,
                undecryptable: vec![("f1".to_owned(), "keyboards_0123_settings.enc".to_owned())],
            };
        }
        "locked" => {
            data.lock =
                Some(DriveLock { started_at: Some("2026-12-30 20:00:00".to_owned()), own_machine: false });
        }
        _ => {}
    }
    data
}

fn recent_notices() -> Vec<AppNotification> {
    let notice = |title: &str, kind: &str, published_at: &str| AppNotification {
        title: title.to_owned(),
        body: "Pipette now keeps your typing statistics.\n\nThank you for using it.".to_owned(),
        kind: kind.to_owned(),
        published_at: published_at.to_owned(),
    };
    notices::recent(&[
        notice("Version 0.6 is out", "Update", "2026-12-01T00:00:00Z"),
        notice("Maintenance of the Hub", "Warning", "2026-11-12T00:00:00Z"),
    ])
}

fn window_of(scene: &str) -> Option<UpdatePrompt> {
    let url = "https://example.invalid/releases".to_owned();
    match scene {
        "update" => Some(UpdatePrompt::Available {
            version: "0.7.0".to_owned(),
            current_version: "0.6.4".to_owned(),
            release_url: url,
        }),
        "failed" => Some(UpdatePrompt::Failed {
            version: "0.7.0".to_owned(),
            code: UpdateError::Signature,
            release_url: url,
            backup_path: None,
        }),
        _ => None,
    }
}

fn props(scene: &str) -> SettingsProps {
    let mut config = ToolsConfig::read(&Object::default());
    config.mcp_enabled = true;
    SettingsProps {
        config,
        sync: sync_data(scene),
        features: Features { mcp: true, pack_windows: true, update_check: true },
        log_dir: None,
        language_name: "English".to_owned(),
        theme: "system".to_owned(),
        theme_pack_name: None,
        layouts: vec![("qwerty".to_owned(), "QWERTY".to_owned())],
        layouts_known: true,
        notices: Notices::Loaded(notices::shown(&recent_notices(), |date| date.chars().take(10).collect())),
        app_version: "0.0.0".to_owned(),
        mcp: Some(McpStatus {
            listening: true,
            endpoint: "/run/user/1000/pipette/mcp.sock".to_owned(),
            user_data: "/home/user/.config/pipette-desktop".to_owned(),
            sidecar_path: Some("/usr/bin/pipette-mcp".to_owned()),
            ..McpStatus::default()
        }),
    }
}

fn main() {
    let mut scene = String::from("tools");
    let (mut scheme, mut factor) = (ColorScheme::Light, 100);
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let value = args.next().unwrap_or_default();
        match flag.as_str() {
            "--scene" => scene = value,
            "--theme" if value == "dark" => scheme = ColorScheme::Dark,
            "--theme" => {}
            "--zoom" => factor = value.parse().unwrap_or(100),
            _ => {
                eprintln!("unknown option {flag}");
                std::process::exit(2);
            }
        }
    }
    gpui_kit::application().with_assets(Assets).run(move |cx| {
        app::init(cx);
        let selection = match scheme {
            ColorScheme::Light => ThemeSelection::Light,
            ColorScheme::Dark => ThemeSelection::Dark,
        };
        theme::set_selection(selection, cx);
        zoom::set_zoom_factor(factor, cx);
        let window_bounds = Bounds::new(point(px(0.), px(0.)), size(px(SIZE.0), px(SIZE.1)));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(window_bounds)),
            ..app::window_options(cx)
        };
        let opened = app::open_window(options, cx, move |window, cx| {
            if let Some(prompt) = window_of(&scene) {
                let dialog = cx.new(|_| UpdateDialog::new(prompt, true)).into();
                return cx.new(|_| Example { dialog });
            }
            if scene == "notice" {
                let shown = notices::shown(&recent_notices(), |date| date.chars().take(10).collect());
                let dialog = cx.new(|_| NoticeDialog::new(shown)).into();
                return cx.new(|_| Example { dialog });
            }
            let props = props(&scene);
            let dialog = cx.new(|cx| SettingsDialog::new(props, window, cx));
            let tab = match scene.as_str() {
                "tools" => SettingsTab::Tools,
                "notification" => SettingsTab::Notification,
                "about" => SettingsTab::About,
                _ => SettingsTab::Data,
            };
            dialog.update(cx, |dialog, cx| dialog.show_tab(tab, cx));
            cx.new(|_| Example { dialog: dialog.into() })
        });
        cx.spawn(async move |cx| {
            let (window, _) = opened.await?;
            // A frame presented before the window was on screen is lost, and
            // nothing asks for it again: present a few more.
            for _ in 0..5 {
                cx.background_executor().timer(Duration::from_millis(500)).await;
                window.update(cx, |_, window, _| window.refresh())?;
            }
            gpui_kit::Result::<()>::Ok(())
        })
        .detach_and_log_err(cx);
    });
}
