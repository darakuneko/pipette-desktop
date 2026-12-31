// SPDX-License-Identifier: GPL-2.0-or-later
//! The Data window with made-up state, for its screenshots.
//! `--scene favorites|saves|typing|application|sync|cloud|trash`,
//! `--theme light|dark`, `--zoom <percent>`.

use std::collections::HashSet;
use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::{
    Bounds, Context, Entity, IntoElement, Render, Window, WindowBounds, WindowOptions, div, point, px, size,
};
use pipette_ui::app;
use pipette_ui::assets::Assets;
use pipette_ui::data::model::{Keyboard, NavPath, Scan};
use pipette_ui::data::{Content, DataDialog, DataProps, DayRow, FavoriteRow, Features, SaveRow, TrashRow};
use pipette_ui::picker::entries::EntryKind;
use pipette_ui::theme::{self, ActivePalette as _, ColorScheme, ThemeSelection};
use pipette_ui::zoom;

const SIZE: (f32, f32) = (1440., 1024.);

struct Example {
    dialog: Entity<DataDialog>,
}

impl Render for Example {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().bg(cx.palette().surface).child(self.dialog.clone())
    }
}

fn page(scene: &str) -> (NavPath, Content) {
    let keyboard = NavPath::Keyboard { uid: "0x1234567890abcdef".to_owned(), name: "GPK60-63R".to_owned() };
    let date = "2026-12-30 21:04:11".to_owned();
    match scene {
        "saves" => {
            let save = |id: &str, label: &str| SaveRow {
                id: id.to_owned(),
                label: label.to_owned(),
                date: date.clone(),
                version: Some(2),
                link: None,
            };
            let entries = Some(vec![save("1", "Daily"), save("2", "Gaming")]);
            (keyboard, Content::Saves { uid: "0x1234567890abcdef".to_owned(), entries })
        }
        "typing" => {
            let day =
                |date: &str, keystrokes, active_ms| DayRow { date: date.to_owned(), keystrokes, active_ms };
            let days = vec![
                day("2026-12-30", 12_480., 5_220_000.),
                day("2026-12-29", 8_312., 3_905_000.),
                day("2026-12-27", 641., 312_000.),
            ];
            let uid = "0x1234567890abcdef".to_owned();
            let content = Content::Typing {
                uid: uid.clone(),
                hash: None,
                days: Some(days),
                zone: "Asia/Tokyo GMT+9".to_owned(),
                unlock: "12/31, 09:00 AM".to_owned(),
            };
            (NavPath::Typing { uid, name: "GPK60-63R".to_owned() }, content)
        }
        "application" => (NavPath::Application, Content::None),
        "cloud" => (NavPath::CloudData, Content::None),
        "trash" => {
            let file = |id: &str, label: &str, restorable| TrashRow {
                id: id.to_owned(),
                label: label.to_owned(),
                updated: "2026-12-01 10:00".to_owned(),
                expires: "2026-12-31 10:00".to_owned(),
                restorable,
            };
            let entries =
                Some(vec![file("a", "keyboards/0x1234/settings", true), file("b", "favorites/macro", false)]);
            (NavPath::Trash, Content::Trash { entries, error: None })
        }
        _ => {
            let row = |id: &str, label: &str| FavoriteRow {
                id: id.to_owned(),
                label: label.to_owned(),
                date: date.clone(),
                link: None,
            };
            let kind = EntryKind::TapDance;
            let entries = vec![row("1", "Copy and paste"), row("2", "Window switcher")];
            (NavPath::Favorites(kind), Content::Favorites { kind, entries })
        }
    }
}

fn props(content: Content) -> DataProps {
    DataProps {
        stored: vec![
            Keyboard { uid: "0x1234567890abcdef".to_owned(), name: "GPK60-63R".to_owned() },
            Keyboard { uid: "0x2".to_owned(), name: "Corne".to_owned() },
        ],
        sync_enabled: true,
        scan: Some(Scan {
            keyboards: vec!["0x3".to_owned()],
            names: vec![("0x3".to_owned(), "Planck".to_owned())],
            favorites: true,
            theme_packs: true,
            typing_test_texts: true,
            undecryptable: vec![("u".to_owned(), "keyboards/0x9/settings".to_owned())],
            ..Scan::default()
        }),
        content,
        features: Features::default(),
        typing: vec![Keyboard { uid: "0x1234567890abcdef".to_owned(), name: "GPK60-63R".to_owned() }],
        ..DataProps::default()
    }
}

fn main() {
    let mut scene = String::from("favorites");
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
        let opened = app::open_window(options, cx, move |_, cx| {
            let (path, content) = page(&scene);
            let open =
                ["local", "local-keyboards", "local-favorites", "local-typing", "sync", "sync-keyboards"];
            let open: HashSet<String> = open.map(str::to_owned).into();
            let dialog = cx.new(|_| DataDialog::new(props(content)));
            dialog.update(cx, |dialog, cx| dialog.resume((Some(path), open), cx));
            cx.new(|_| Example { dialog })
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
