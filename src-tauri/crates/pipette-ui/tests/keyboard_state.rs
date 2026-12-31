// SPDX-License-Identifier: GPL-2.0-or-later
//! What the keys are painted with in each state, what is rebuilt when, and the
//! changed-key flash.

mod common;
mod keyboard_support;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use common::init;
use gpui_kit::{MouseButton, TestAppContext};
use keyboard_support::*;
use pipette_layout::MatrixPos;
use pipette_ui::keyboard::{
    Fill, Flash, Heatmap, HeatmapCell, KeyMarks, KeyStyle, LabelTone, Outline, Part, RenderStats, Slot,
    flash_opacity,
};
use pipette_ui::theme::{self, ThemeSelection};

fn style(kb: &Kb, cx: &mut TestAppContext, slot: Slot) -> KeyStyle {
    let view = kb.view(cx);
    view.read_with(cx, |view, cx| view.style_of(slot, cx)).expect("a key")
}

fn stats(kb: &Kb, cx: &mut TestAppContext) -> RenderStats {
    kb.read(cx, |view| view.stats())
}

#[gpui_kit::test]
fn each_state_gives_its_fill(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    assert_eq!(style(&kb, cx, PLAIN).fill, Fill::Key);
    assert_eq!(style(&kb, cx, MASKED).inner_fill, Fill::Mask);

    let cell = HeatmapCell { total: 10., tap: 10., hold: 5. };
    let cells = HashMap::from([(MatrixPos::new(0, 0), cell), (MatrixPos::new(0, 2), cell)]);
    let heatmap = Arc::new(Heatmap { cells, max_total: 10., max_tap: 10., max_hold: 10. });
    kb.set_props(cx, |props| {
        props.marks.fills = Arc::new(HashMap::from([(PLAIN, Fill::Duplicate), (SECOND, Fill::Duplicate)]));
    });
    assert_eq!(style(&kb, cx, PLAIN).fill, Fill::Duplicate);
    kb.set_props(cx, |props| props.marks.heatmap = Some(heatmap));
    assert!(matches!(style(&kb, cx, PLAIN).fill, Fill::Hsl(_)), "the heatmap is over a custom fill");
    assert_eq!(style(&kb, cx, SECOND).fill, Fill::Duplicate);
    let masked = style(&kb, cx, MASKED);
    assert!(matches!((masked.fill, masked.inner_fill), (Fill::Hsl(hold), Fill::Hsl(tap)) if hold != tap));

    // Each state wins over the ones below it.
    for (set_state, fill) in [
        (0, Fill::EverPressed),
        (1, Fill::Highlighted),
        (2, Fill::MultiSelected),
        (3, Fill::Selected),
        (4, Fill::Pressed),
    ] {
        kb.set_props(cx, |props| match set_state {
            0 => props.marks.ever_pressed = set(&[PLAIN]),
            1 => props.marks.highlighted = set(&[PLAIN]),
            2 => props.marks.multi_selected = set(&[PLAIN]),
            3 => props.marks.selected = Some(PLAIN),
            _ => props.marks.pressed = set(&[PLAIN]),
        });
        assert_eq!(style(&kb, cx, PLAIN).fill, fill);
    }
    assert_eq!(style(&kb, cx, PLAIN).outline, Outline::Selected);

    kb.set_props(cx, |props| {
        props.marks.selected = Some(CCW);
        props.marks.selected_mask_part = true;
        props.marks.remapped = set(&[CW]);
    });
    let encoder = style(&kb, cx, CCW);
    assert_eq!((encoder.fill, encoder.inner_outline), (Fill::Key, Outline::Selected));
    assert_eq!(style(&kb, cx, CW).label, LabelTone::Remap);
}

#[gpui_kit::test]
fn the_part_under_the_pointer_takes_the_hover_fill_when_asked(cx: &mut TestAppContext) {
    init(cx);
    let mut hovering = props();
    hovering.options.hover_mask_parts = true;
    let kb = Kb::open(cx, hovering);
    let (outer, inner) = (kb.at(cx, MASKED, Part::Outer), kb.at(cx, MASKED, Part::Inner));
    kb.move_to(cx, outer, None);
    assert_eq!(style(&kb, cx, MASKED).fill, Fill::Hover);
    kb.move_to(cx, inner, None);
    let masked = style(&kb, cx, MASKED);
    assert_eq!((masked.fill, masked.inner_fill), (Fill::Key, Fill::Hover));
}

#[gpui_kit::test]
fn only_what_a_change_reaches_is_rebuilt(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    let built = stats(&kb, cx);
    assert_eq!((built.scene_builds, built.legend_builds, built.path_builds), (1, 1, 1));

    // A frame for something else replays the keyboard's last drawing.
    kb.ui.with(cx, |window, cx| window.draw(cx).clear(cx));
    assert_eq!(stats(&kb, cx), built);

    // States, the pointer and a drag repaint from the caches.
    let at = kb.at(cx, PLAIN, Part::Outer);
    let to = kb.at(cx, ISO, Part::Outer);
    kb.set_props(cx, |props| props.marks.pressed = set(&[PLAIN]));
    kb.down(cx, at, MouseButton::Left);
    kb.move_to(cx, to, Some(MouseButton::Left));
    kb.up(cx, to, MouseButton::Left);
    let after = stats(&kb, cx);
    assert!(after.paints > built.paints);
    assert_eq!((after.scene_builds, after.legend_builds, after.path_builds), (1, 1, 1));

    // So does a theme.
    kb.ui.with(cx, |_, cx| theme::set_selection(ThemeSelection::Dark, cx));
    kb.ui.frame(cx);
    let dark = stats(&kb, cx);
    assert_eq!((dark.scene_builds, dark.legend_builds, dark.path_builds), (1, 1, 1));
    assert!(dark.paints > after.paints);

    // Equal values under new pointers are not a change.
    kb.set_props(cx, |props| {
        props.keys = props.keys.to_vec().into();
        props.legends = Arc::new((*props.legends).clone());
    });
    assert_eq!(stats(&kb, cx).scene_builds, 1);
    kb.set_props(cx, |props| props.scale = 2.);
    let scaled = stats(&kb, cx);
    assert_eq!((scaled.scene_builds, scaled.legend_builds, scaled.path_builds), (2, 2, 2));
}

#[gpui_kit::test]
fn changed_keys_flash_and_fade_away(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    let started_at = cx.executor().now();
    kb.set_props(cx, |props| {
        props.marks.flash = Some(Flash { slots: set(&[PLAIN, CW]), started_at });
    });
    // The label sits on the flash colour, over the key's own fill.
    let flashed = style(&kb, cx, PLAIN);
    assert_eq!((flashed.fill, flashed.label), (Fill::Key, LabelTone::Inverted));
    // The hold needs no frame; a timer starts the fade.
    let held = stats(&kb, cx).paints;
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    assert_eq!(stats(&kb, cx).paints, held);
    cx.executor().advance_clock(Duration::from_millis(101));
    cx.run_until_parked();
    assert!(stats(&kb, cx).paints > held);
    kb.ui.advance(cx, Duration::from_millis(300));
    assert_eq!(style(&kb, cx, PLAIN).label, LabelTone::Label);
}

#[test]
fn the_flash_holds_and_then_eases_out() {
    let opacity = |ms| flash_opacity(Duration::from_millis(ms));
    assert_eq!((opacity(0), opacity(500), opacity(700)), (Some(1.), Some(1.), None));
    // `ease-out` is past two thirds of the way at half the time.
    let half = opacity(600).expect("fading");
    assert!((half - 0.315).abs() < 0.01, "{half}");
    assert!(opacity(699).is_some_and(|last| last < 0.02));
}

#[gpui_kit::test]
fn marks_that_paint_the_same_draw_nothing(cx: &mut TestAppContext) {
    init(cx);
    let kb = Kb::open(cx, props());
    let view = kb.view(cx);
    let drawn = stats(&kb, cx);
    let poll = |cx: &mut TestAppContext, pressed: &[Slot]| {
        let marks = KeyMarks { pressed: set(pressed), ..KeyMarks::default() };
        view.update(cx, |view, cx| view.set_marks(marks, cx));
        kb.draw_changes(cx);
    };
    for _ in 0..50 {
        poll(cx, &[]);
    }
    assert_eq!(stats(&kb, cx), drawn);
    poll(cx, &[PLAIN]);
    let pressed = stats(&kb, cx);
    assert_eq!(pressed.paints, drawn.paints + 1);
    assert_eq!(style(&kb, cx, PLAIN).fill, Fill::Pressed);
    poll(cx, &[PLAIN]);
    assert_eq!(stats(&kb, cx), pressed);
}
