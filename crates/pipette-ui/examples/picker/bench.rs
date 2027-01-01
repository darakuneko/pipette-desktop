// SPDX-License-Identifier: GPL-2.0-or-later
//! Times the CPU side of one change in the real window: the change with what it
//! causes, then the frame (render, layout, prepaint and paint) with the
//! platform's text system. Presenting the frame on the GPU is not included.

use std::time::{Duration, Instant};

use gpui_kit::prelude::*;
use gpui_kit::{AnyWindowHandle, App, AsyncApp, Entity, Window};
use pipette_ui::picker::categories::ViewType;
use pipette_ui::picker::{KeyPopover, KeyPopoverProps, Picker};

use crate::{Example, key_bounds, scenes, type_key};

const FRAMES: usize = 200;

struct Bench<'a> {
    window: AnyWindowHandle,
    cx: &'a mut AsyncApp,
}

impl Bench<'_> {
    /// Runs `act` in an update of its own, so that what it causes is done when
    /// it returns.
    fn act(&mut self, act: impl FnOnce(&mut Window, &mut App)) -> gpui_kit::Result<()> {
        self.cx.update_window(self.window, |_, window, cx| act(window, cx))
    }

    fn draw(&mut self) -> gpui_kit::Result<()> {
        self.act(|window, cx| window.draw(cx).clear(cx))
    }

    /// Changes and draws [`FRAMES`] times and reports the median and the 95th
    /// percentile.
    fn time(
        &mut self,
        name: &str,
        mut change: impl FnMut(usize, &mut Window, &mut App),
    ) -> gpui_kit::Result<()> {
        let mut samples = Vec::with_capacity(FRAMES);
        for frame in 0..FRAMES {
            let start = Instant::now();
            self.act(|window, cx| change(frame, window, cx))?;
            self.draw()?;
            samples.push(start.elapsed());
        }
        samples.sort();
        let micros = |at: usize| samples[at.min(samples.len() - 1)].as_secs_f64() * 1e6;
        println!(
            "{name:<52} median {:>8.1} us   p95 {:>8.1} us",
            micros(FRAMES / 2),
            micros(FRAMES * 95 / 100)
        );
        Ok(())
    }
}

fn picker_times(bench: &mut Bench, picker: &Entity<Picker>) -> gpui_kit::Result<()> {
    bench.draw()?;
    bench.time("window redrawn, picker unchanged (cached pane)", |_, _, _| {})?;
    for (from, to) in [("basic", "layers"), ("basic", "tapDance"), ("layers", "modifiers")] {
        bench.time(&format!("tab switch {from} <-> {to}"), |frame, _, cx| {
            let tab = if frame % 2 == 0 { to } else { from };
            picker.update(cx, |picker, cx| picker.select_tab(tab, cx));
        })?;
    }
    bench.act(|_, cx| picker.update(cx, |picker, cx| picker.select_tab("basic", cx)))?;
    bench.draw()?;
    bench.time("basic pane rebuilt (new props)", |frame, _, cx| {
        picker.update(cx, |picker, cx| {
            let mut props = picker.props().clone();
            props.split = frame % 2 == 0;
            picker.set_props(props, cx);
        });
    })?;
    bench.time("basic pane, view switched", |frame, _, cx| {
        picker.update(cx, |picker, cx| {
            let mut props = picker.props().clone();
            props.view = if frame % 2 == 0 { ViewType::List } else { ViewType::Ansi };
            picker.set_props(props, cx);
        });
    })
}

/// The popover's search, over the picker, with a box that starts empty.
async fn popover_times(bench: &mut Bench<'_>, example: &Entity<Example>) -> gpui_kit::Result<()> {
    let mut popover = None;
    bench.act(|window, cx| {
        let table = scenes::table();
        let code = table.deserialize("KC_NO");
        let mut props = KeyPopoverProps::new(table, key_bounds(), code);
        props.settings.empty_initial = true;
        props.current_layer = Some(0);
        let view: Entity<KeyPopover> = cx.new(|cx| KeyPopover::new("popover", props, window, cx));
        example.update(cx, |example, cx| {
            example.popover = Some(view.clone());
            cx.notify();
        });
        popover = Some(view);
    })?;
    let Some(popover) = popover else { return Ok(()) };
    // It takes its place and the focus over the next frames.
    for _ in 0..4 {
        bench.draw()?;
        bench.cx.background_executor().timer(Duration::from_millis(50)).await;
    }
    bench.time("popover open, unchanged", |_, _, _| {})?;
    // Every other press types a letter and then removes it.
    for letter in ["e", "s"] {
        bench.act(|window, cx| type_key(letter, window, cx))?;
        bench.draw()?;
        let mut found = 0;
        bench.act(|_, cx| found = popover.update(cx, |popover, cx| popover.results(cx).len()))?;
        bench.act(|window, cx| type_key("backspace", window, cx))?;
        bench.draw()?;
        assert!(found > 0, "the box takes the keys");
        let name = format!("search key press \"{letter}\" ({found} results) and backspace");
        bench.time(&name, |frame, window, cx| {
            type_key(if frame % 2 == 0 { letter } else { "backspace" }, window, cx);
        })?;
    }
    Ok(())
}

pub async fn run(
    window: AnyWindowHandle,
    example: Entity<Example>,
    cx: &mut AsyncApp,
) -> gpui_kit::Result<()> {
    let picker = cx.update(|cx| example.read(cx).picker.clone());
    let mut bench = Bench { window, cx };
    if let Some(picker) = picker {
        picker_times(&mut bench, &picker)?;
    }
    popover_times(&mut bench, &example).await
}
