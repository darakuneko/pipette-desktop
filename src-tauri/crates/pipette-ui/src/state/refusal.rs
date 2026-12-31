// SPDX-License-Identifier: GPL-2.0-or-later
//! Refusing to start while the 0.4 build or another owner of the userData
//! directory runs, or while the running app does not answer: the reason goes
//! to stderr and into a window of its own (English, as the app has not read
//! its translations), then the process exits with 1. Without a display there
//! is no window.

use std::panic::{self, AssertUnwindSafe};
use std::path::Path;
use std::process::ExitCode;

use gpui_kit::{
    App, AppContext as _, Bounds, Context, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, TitlebarOptions, Window, WindowBounds, WindowOptions, div, px, size,
};
use pipette_i18n::{Args, Catalog};
use pipette_services::owner::OwnerError;

use crate::assets::Assets;
use crate::components::{Button, ButtonVariant};
use crate::metrics::{LINE_SM, TEXT_SM, space};
use crate::state::startup_failure;
use crate::theme::ActivePalette as _;

/// Why the app does not start: the 0.4 build (process `pid`, when known)
/// holds `dir`, as its lock file `lock` says.
pub fn v04_running(dir: &Path, pid: Option<u32>, lock: &Path) -> String {
    let process = pid.map(|pid| format!(" (process {pid})")).unwrap_or_default();
    format!(
        "Pipette can't start because an older version of Pipette{process} is running with the same data \
         folder:\n{}\n\nQuit the older version, then start Pipette again. If no older version of Pipette is \
         running, its lock file was left behind: remove\n{}\nand start Pipette again.",
        dir.display(),
        lock.display()
    )
}

/// Why the app does not start: this process cannot have the data folder to
/// itself (`pipette_services::owner`).
pub fn data_folder_refused(err: &OwnerError) -> String {
    match err {
        OwnerError::InUse { dir } => format!(
            "Pipette can't start because another Pipette is using the same data folder:\n{}\n\nIt may still \
             be saving and closing. Try again in a moment.",
            dir.display()
        ),
        OwnerError::Lock { .. } => format!("Pipette can't start: {err}"),
    }
}

/// Why a second start does not go on: the running app holds the instance's
/// name and does not answer.
pub fn not_responding() -> String {
    Catalog::english().t("app.instanceNotResponding", &Args::new())
}

/// Why the app does not start: the lock file `lock` in the data folder could
/// not be opened to lock the folder against the 0.4 build.
#[cfg(target_os = "windows")]
pub fn lock_failed(lock: &Path, err: &dyn std::fmt::Display) -> String {
    format!(
        "Pipette can't start because it can't open the lock file of its data folder:\n{}\n\n{err}",
        lock.display()
    )
}

struct Refusal {
    message: SharedString,
}

impl Render for Refusal {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let lines = self.message.split('\n').map(|line| div().child(line.to_owned()));
        div()
            .size_full()
            .flex()
            .flex_col()
            .justify_between()
            .gap(space(4.))
            .p(space(6.))
            .bg(palette.surface_alt)
            .text_color(palette.content)
            .text_size(TEXT_SM)
            .line_height(LINE_SM)
            .child(div().flex().flex_col().min_h(px(20.)).children(lines))
            .child(
                div().flex().justify_end().child(
                    Button::new("refusal-ok", "OK")
                        .variant(ButtonVariant::Primary)
                        .on_click(|_, _, cx| cx.quit()),
                ),
            )
    }
}

fn show(message: String) {
    let same = message.clone();
    let ran = panic::catch_unwind(AssertUnwindSafe(move || window(message)));
    if ran.is_err() {
        startup_failure::show(&same);
    }
}

/// The window of its own; the system's dialog when it cannot be drawn.
fn window(message: String) {
    gpui_kit::application().with_assets(Assets).run(move |cx: &mut App| {
        let same = message.clone();
        crate::app::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(480.), px(260.)), cx))),
            titlebar: Some(TitlebarOptions {
                title: Some(crate::app::APP_TITLE.into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let opened = crate::app::open_window(options, cx, move |_, cx| {
            cx.new(|_| Refusal { message: message.into() })
        });
        cx.spawn(async move |cx| {
            if opened.await.is_err() {
                cx.background_spawn(async move { startup_failure::show(&same) }).await;
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
}

/// Reports `message` and gives the exit code of a refused start.
pub fn refuse(message: &str) -> ExitCode {
    eprintln!("cannot start: {message}");
    let display = ["DISPLAY", "WAYLAND_DISPLAY"]
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()));
    if display || cfg!(not(target_os = "linux")) {
        show(message.to_owned());
    }
    ExitCode::FAILURE
}
