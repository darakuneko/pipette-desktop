// SPDX-License-Identifier: GPL-2.0-or-later
//! Times the CPU side of a window frame (render, layout, prepaint and paint)
//! in the real window, with the platform's text system. Presenting the frame
//! on the GPU is not included.

use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Entity, InputEvent, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Render, Window, div,
};
use pipette_layout::MatrixPos;
use pipette_ui::keyboard::{Flash, KeyboardView, KeycodeTile, Part, Slot, TileHandler};
use pipette_ui::metrics::space;

use crate::layouts;

const FRAMES: usize = 200;

/// Draws `FRAMES` frames, preparing each with `before`, and reports the median
/// and the 95th percentile.
fn time(name: &str, window: &mut Window, cx: &mut App, mut before: impl FnMut(usize, &mut Window, &mut App)) {
    let mut samples: Vec<Duration> = (0..FRAMES)
        .map(|frame| {
            before(frame, window, cx);
            let start = Instant::now();
            window.draw(cx).clear(cx);
            start.elapsed()
        })
        .collect();
    samples.sort();
    let micros = |at: usize| samples[at.min(samples.len() - 1)].as_secs_f64() * 1e6;
    println!("{name:<44} median {:>8.1} us   p95 {:>8.1} us", micros(FRAMES / 2), micros(FRAMES * 95 / 100));
}

fn run_board(view: &Entity<KeyboardView>, window: &mut Window, cx: &mut App) {
    let dirty = view.clone();
    time("window redrawn, keyboard unchanged (cached)", window, cx, |_, _, _| {});
    time("keyboard repainted from its caches", window, cx, |_, _, cx| {
        dirty.update(cx, |_, cx| cx.notify());
    });

    let one: std::collections::HashSet<Slot> = [Slot::Key(MatrixPos::new(1, 1))].into();
    let one = Arc::new(one);
    // A start in the future keeps the flash at full strength.
    let started_at = cx.background_executor().now() + Duration::from_secs(3600);
    view.update(cx, |view, cx| {
        let mut props = view.props().clone();
        props.marks.flash = Some(Flash { slots: one, started_at });
        view.set_props(props, window, cx);
    });
    time("one key flashing", window, cx, |_, _, cx| {
        dirty.update(cx, |_, cx| cx.notify());
    });
    view.update(cx, |view, cx| {
        let mut props = view.props().clone();
        props.marks.flash = None;
        props.options.drag_swap = true;
        view.set_props(props, window, cx);
    });
    window.draw(cx).clear(cx);

    let at = |view: &Entity<KeyboardView>, cx: &mut App, row, col| {
        view.read(cx).part_position(Slot::Key(MatrixPos::new(row, col)), Part::Outer).expect("a key")
    };
    let (from, to, other) = (at(view, cx, 0, 0), at(view, cx, 3, 4), at(view, cx, 3, 5));
    let modifiers = Modifiers::default();
    let down = MouseDownEvent {
        button: MouseButton::Left,
        position: from,
        modifiers,
        click_count: 1,
        first_mouse: false,
    };
    window.dispatch_event(down.to_platform_input(), cx);
    let move_to = |position, window: &mut Window, cx: &mut App| {
        let event = MouseMoveEvent { position, pressed_button: Some(MouseButton::Left), modifiers };
        window.dispatch_event(event.to_platform_input(), cx);
    };
    move_to(to, window, cx);
    assert!(view.read(cx).dragging().is_some(), "the drag started");
    time("dragging, the target changing each frame", window, cx, |frame, window, cx| {
        move_to(if frame % 2 == 0 { to } else { other }, window, cx);
    });
    let up = MouseUpEvent { button: MouseButton::Left, position: from, modifiers, click_count: 1 };
    window.dispatch_event(up.to_platform_input(), cx);
}

fn set_scale(view: &Entity<KeyboardView>, scale: f64, window: &mut Window, cx: &mut App) {
    view.update(cx, |view, cx| {
        let mut props = view.props().clone();
        props.scale = scale;
        view.set_props(props, window, cx);
    });
}

/// A change of scale: the geometry, the legends and the paths are built
/// again. At a size not seen before, glyphs and the pictures of turned
/// legends are rasterised too.
fn run_cold(view: &Entity<KeyboardView>, window: &mut Window, cx: &mut App) {
    time("scale back and forth: everything rebuilt", window, cx, |frame, window, cx| {
        set_scale(view, if frame % 2 == 0 { 0.9 } else { 1. }, window, cx);
    });
    let mut samples: Vec<Duration> = (0..10)
        .map(|frame| {
            set_scale(view, 0.7 + f64::from(frame) * 0.017, window, cx);
            let start = Instant::now();
            window.draw(cx).clear(cx);
            start.elapsed()
        })
        .collect();
    samples.sort();
    let millis = |at: usize| samples[at].as_secs_f64() * 1e3;
    println!(
        "{:<44} median {:>8.1} ms   max {:>8.1} ms",
        "a size never seen (10 frames)",
        millis(5),
        millis(9)
    );
    set_scale(view, 1., window, cx);
}

/// Runs every measurement on the view showing `layouts::many`.
pub fn run(view: &Entity<KeyboardView>, window: &mut Window, cx: &mut App) {
    for (name, rotation) in [("150 upright keys", 0.), ("150 turned keys", 7.)] {
        view.update(cx, |view, cx| view.set_props(layouts::many(150, rotation), window, cx));
        window.refresh();
        let start = Instant::now();
        window.draw(cx).clear(cx);
        println!("--- {name}: first frame {:.1} ms", start.elapsed().as_secs_f64() * 1e3);
        let before = view.read(cx).stats();
        run_board(view, window, cx);
        let after = view.read(cx).stats();
        println!(
            "builds during the runs above: geometry +{}, legends +{}, paths +{}",
            after.scene_builds - before.scene_builds,
            after.legend_builds - before.legend_builds,
            after.path_builds - before.path_builds,
        );
        run_cold(view, window, cx);
    }
}

/// Keycode tiles filling a window, as a picker shows them.
pub struct TileWall(pub usize);

impl Render for TileWall {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let handler: TileHandler = Rc::new(|_, _, _, _| {});
        div().flex().flex_wrap().gap(space(1.)).children(
            (0..self.0)
                .map(move |i| KeycodeTile::new(("tile", i), format!("K{i}")).on_event(handler.clone())),
        )
    }
}

/// Times a window of `count` tiles, rebuilt and cached.
pub fn run_tiles(wall: &Entity<TileWall>, count: usize, window: &mut Window, cx: &mut App) {
    println!("--- {count} keycode tiles");
    window.refresh();
    window.draw(cx).clear(cx);
    time("window redrawn, tiles unchanged (cached)", window, cx, |_, _, _| {});
    let dirty = wall.clone();
    time("tiles rebuilt and repainted", window, cx, |_, _, cx| {
        dirty.update(cx, |_, cx| cx.notify());
    });
}

/// Times one frame after `change`, `runs` times, and reports the median and
/// the longest.
fn changes(
    name: &str,
    runs: usize,
    window: &mut Window,
    cx: &mut App,
    mut change: impl FnMut(usize, &mut Window, &mut App),
) {
    let mut samples: Vec<Duration> = (0..runs)
        .map(|run| {
            change(run, window, cx);
            let start = Instant::now();
            window.draw(cx).clear(cx);
            start.elapsed()
        })
        .collect();
    samples.sort();
    let millis = |at: usize| samples[at].as_secs_f64() * 1e3;
    println!("{name:<44} median {:>8.1} ms   max {:>8.1} ms", millis(runs / 2), millis(runs - 1));
}

/// The 60-key turned split, as a layer switch, a tab switch and a zoom meet
/// it. `show` puts the keyboard on the screen or takes it away.
pub fn run_turned(
    view: &Entity<KeyboardView>,
    window: &mut Window,
    cx: &mut App,
    mut show: impl FnMut(bool, &mut Window, &mut App),
) {
    println!("--- 60-key turned split");
    let legends = |layer: usize, window: &mut Window, cx: &mut App| {
        view.update(cx, |view, cx| {
            let props = layouts::turned_split(layer);
            let mut next = view.props().clone();
            next.legends = props.legends;
            view.set_props(next, window, cx);
        });
    };
    changes("first frame", 1, window, cx, |_, window, cx| {
        view.update(cx, |view, cx| view.set_props(layouts::turned_split(0), window, cx));
    });
    changes("shown again", 10, window, cx, |_, window, cx| {
        show(false, window, cx);
        window.draw(cx).clear(cx);
        show(true, window, cx);
    });
    changes("a layer never shown", 10, window, cx, |run, window, cx| legends(run + 1, window, cx));
    changes("a layer shown before", 10, window, cx, |run, window, cx| legends(run % 2, window, cx));
    changes("a keymap scale never used", 10, window, cx, |run, window, cx| {
        set_scale(view, 1.01 + run as f64 * 0.01, window, cx);
    });
    changes("a UI zoom never used", 10, window, cx, |run, _, cx| {
        pipette_ui::zoom::set_zoom_factor(101 + run as u32, cx);
    });
    pipette_ui::zoom::set_zoom_factor(100, cx);
    set_scale(view, 1., window, cx);
}
