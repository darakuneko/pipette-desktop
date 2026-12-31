// SPDX-License-Identifier: GPL-2.0-or-later
//! Compact mode on a headless window: the animation, the size asked, the
//! size given back and the size saved meanwhile.

#![allow(clippy::unwrap_used)]

use std::time::Duration;

use gpui_kit::{
    AnyWindowHandle, AppContext as _, Context, IntoElement, Render, TestAppContext, Window, div, px, size,
};
use pipette_ui::state::window_controls::{enter_compact_mode, fitted_size, leave_compact_mode};

struct Blank;

impl Render for Blank {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// Lets the animation's timer run to its end.
fn run(cx: &mut TestAppContext) {
    for _ in 0..40 {
        cx.executor().advance_clock(Duration::from_millis(16));
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn compact_mode_takes_its_size_and_gives_the_old_one_back(cx: &mut TestAppContext) {
    let window: AnyWindowHandle = cx.open_window(size(px(1400.), px(1040.)), |_, _| Blank).into();
    // The test platform moves the bounds without telling the window, so the
    // bounds are read, not the viewport.
    let size_now = |cx: &mut TestAppContext| {
        let bounds = cx.update_window(window, |_, window, _| window.bounds()).unwrap();
        (bounds.size.width.as_f32(), bounds.size.height.as_f32())
    };

    cx.update_window(window, |_, window, cx| enter_compact_mode(window, cx, Some((400., 157.)))).unwrap();
    run(cx);
    assert_eq!(size_now(cx), (400., 157.));
    cx.simulate_window_resize(window, size(px(600.), px(157.)));
    let fitted = cx.update_window(window, |_, window, _| fitted_size(window, (800., 300.))).unwrap();
    assert_eq!(fitted, (600., 225.));

    let left = cx.update_window(window, |_, window, cx| leave_compact_mode(window, cx)).unwrap();
    run(cx);
    assert_eq!(size_now(cx), (1400., 1040.));
    // It answers the size it left.
    let answered = cx.foreground_executor().clone().block_test(left);
    assert_eq!(answered, (600., 157.));
}
