// SPDX-License-Identifier: GPL-2.0-or-later
//! Prints every key event, and checks that an app-level entity keeps
//! working while its window is closed and opened again.

use std::time::Duration;

use gpui_kit::*;

struct Session {
    ticks: u32,
}

struct Probe {
    session: Entity<Session>,
    focus: FocusHandle,
}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(|e, _, _| {
                println!(
                    "KEY code={:?} key={:?} char={:?} shift={}",
                    last_key_code(),
                    e.keystroke.key,
                    e.keystroke.key_char,
                    e.keystroke.modifiers.shift
                )
            })
            .child(format!("ticks {}", self.session.read(cx).ticks))
    }
}

fn open(session: Entity<Session>, cx: &mut App) {
    gpui_kit::open_window(WindowOptions::default(), cx, move |window, cx| {
        cx.new(|cx| {
            let focus = cx.focus_handle();
            focus.focus(window, cx);
            Probe { session, focus }
        })
    })
    .detach_and_log_err(cx);
}

/// The XKB keycode of the key event being handled, where the platform tells.
fn last_key_code() -> Option<u32> {
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    {
        gpui_platform_linux::last_key_code()
    }
    #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
    {
        None
    }
}

fn main() {
    let app = gpui_kit::application().with_quit_mode(QuitMode::Explicit);
    app.run(|cx| {
        gpui_kit::init(cx);
        let session = cx.new(|_| Session { ticks: 0 });
        open(session.clone(), cx);
        cx.spawn(async move |cx| {
            for step in 0..120u32 {
                cx.background_executor().timer(Duration::from_millis(100)).await;
                cx.update(|cx| {
                    session.update(cx, |s, cx| {
                        s.ticks += 1;
                        cx.notify();
                    });
                    if step == 79 {
                        println!("CLOSE windows={} ticks={}", cx.windows().len(), session.read(cx).ticks);
                        for window in cx.windows() {
                            window.update(cx, |_, window, _| window.remove_window()).ok();
                        }
                    }
                    if step == 99 {
                        println!("CLOSED windows={} ticks={}", cx.windows().len(), session.read(cx).ticks);
                        open(session.clone(), cx);
                    }
                    if step == 119 {
                        println!("REOPENED windows={} ticks={}", cx.windows().len(), session.read(cx).ticks);
                        cx.quit();
                    }
                });
            }
        })
        .detach();
    });
}
