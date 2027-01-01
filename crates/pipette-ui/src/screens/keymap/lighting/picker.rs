// SPDX-License-Identifier: GPL-2.0-or-later
//! The colour picker (`HSVColorPicker.tsx`): a palette of a hundred colours,
//! or a saturation and value area over a hue bar, and the colour itself.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Bounds, Context, DragMoveEvent, Empty, IntoElement, MouseButton, MouseDownEvent, Pixels,
    Point, Rgba, TestSupportExt as _, canvas, div, linear_color_stop, linear_gradient, relative, rgb, rgba,
};

use super::LightingDialog;
use super::color::{Hsv, byte, nearest, palette};
use crate::components::{Button, ButtonVariant};
use crate::i18n::Translate as _;
use crate::metrics::{RADIUS, RADIUS_LG, rem, space};
use crate::theme::ActivePalette as _;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum PickerMode {
    #[default]
    Palette,
    Hsv,
}

/// The dragged part of the HSV side.
#[derive(Clone, Copy)]
struct DragArea;
#[derive(Clone, Copy)]
struct DragHue;

/// Where the two parts of the HSV side were last drawn.
#[derive(Default)]
pub(super) struct PickerBounds {
    area: Rc<Cell<Bounds<Pixels>>>,
    hue: Rc<Cell<Bounds<Pixels>>>,
}

/// The place of `at` in `bounds`, from 0 to 1 each way.
fn place(at: Point<Pixels>, bounds: Bounds<Pixels>) -> (f64, f64) {
    let along = |at: Pixels, from: Pixels, length: Pixels| {
        if length <= Pixels::ZERO {
            return 0.;
        }
        f64::from((at - from) / length).clamp(0., 1.)
    };
    (along(at.x, bounds.left(), bounds.size.width), along(at.y, bounds.top(), bounds.size.height))
}

/// Records where its parent is drawn.
fn measure(into: &Rc<Cell<Bounds<Pixels>>>) -> impl IntoElement {
    let into = Rc::clone(into);
    canvas(move |bounds, _, _| into.set(bounds), |_, (), _, _| {}).absolute().size_full()
}

/// The hue `degrees` at full saturation and value.
fn pure(degrees: f64) -> Rgba {
    rgb(Hsv::new(byte(degrees / 360. * 255.), 255, 255).packed())
}

impl LightingDialog {
    pub(super) fn picker(&self, color: Hsv, cx: &mut Context<Self>) -> AnyElement {
        let mode = self.mode;
        let toggle = |id: &'static str, key: &str, own: PickerMode, cx: &mut Context<Self>| {
            let variant =
                if mode == own { ButtonVariant::ChoiceActive } else { ButtonVariant::ChoiceInactive };
            Button::new(id, cx.t(key)).variant(variant).on_click(cx.listener(move |this, _, _, cx| {
                this.mode = own;
                cx.notify();
            }))
        };
        let toggles = div()
            .flex()
            .gap(space(1.5))
            .child(toggle(
                "picker-mode-palette",
                "editor.lighting.colorPicker.palette",
                PickerMode::Palette,
                cx,
            ))
            .child(toggle("picker-mode-hsv", "editor.lighting.colorPicker.hsv", PickerMode::Hsv, cx));
        let body = match mode {
            PickerMode::Palette => self.palette_grid(color, cx),
            PickerMode::Hsv => self.hsv_area(color, cx),
        };
        let preview = div()
            .id("color-preview")
            .test_support()
            .h(space(8.))
            .w_full()
            .rounded(RADIUS)
            .border_1()
            .border_color(cx.palette().edge)
            .bg(rgb(color.packed()));
        div()
            .flex()
            .flex_col()
            .w(rem(240.))
            .gap(space(3.))
            .child(toggles)
            .child(body)
            .child(preview)
            .into_any_element()
    }

    fn palette_grid(&self, color: Hsv, cx: &mut Context<Self>) -> AnyElement {
        let colors = palette();
        let selected = nearest(&colors, color);
        let ring = cx.palette().content_inverse;
        let cell = space(6.);
        let cells = colors.iter().enumerate().map(|(index, &entry)| {
            div()
                .id(("palette-cell", index))
                .test_support()
                .size(cell)
                .flex_shrink_0()
                .cursor_pointer()
                .bg(rgb(entry.packed()))
                .on_click(cx.listener(move |this, _, window, cx| this.pick(entry, window, cx)))
        });
        // Over the cells, so that no neighbour covers it.
        let marker = div()
            .absolute()
            .left(rem(24. * (selected % 10) as f32 - 3.))
            .top(rem(24. * (selected / 10) as f32 - 3.))
            .size(rem(30.))
            .p(rem(1.))
            .border_1()
            .border_color(rgba(0x0000_004d))
            .child(div().size_full().border_2().border_color(ring));
        div().relative().flex().flex_wrap().w(rem(240.)).children(cells).child(marker).into_any_element()
    }

    fn hsv_area(&self, color: Hsv, cx: &mut Context<Self>) -> AnyElement {
        let degrees = f64::from(color.hue) / 255. * 360.;
        let white = rgb(0x00ff_ffff);
        let clear_white = rgba(0xffff_ff00);
        let black = rgb(0x0000_0000);
        let clear_black = rgba(0x0000_0000);
        let layer = || div().absolute().size_full().rounded(RADIUS_LG);
        let thumb = |size: f32| {
            div()
                .absolute()
                .size(rem(size))
                .ml(rem(-size / 2.))
                .mt(rem(-size / 2.))
                .rounded_full()
                .border_2()
                // White in every theme: it lies on the colours.
                .border_color(white)
                .shadow_sm()
        };
        let area = div()
            .id("sv-picker")
            .test_support()
            .relative()
            .h(rem(180.))
            .rounded(RADIUS_LG)
            .cursor_crosshair()
            .bg(pure(degrees))
            .child(layer().bg(linear_gradient(
                90.,
                linear_color_stop(white, 0.),
                linear_color_stop(clear_white, 1.),
            )))
            .child(layer().bg(linear_gradient(
                0.,
                linear_color_stop(black, 0.),
                linear_color_stop(clear_black, 1.),
            )))
            .child(measure(&self.bounds.area))
            .child(
                thumb(14.)
                    .left(relative(f32::from(color.sat) / 255.))
                    .top(relative(1. - f32::from(color.val) / 255.)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    this.pick_area(event.position, this.bounds.area.get(), window, cx);
                }),
            )
            .on_drag(DragArea, |_, _, _, cx| cx.new(|_| Empty))
            .on_drag_move(cx.listener(|this, event: &DragMoveEvent<DragArea>, window, cx| {
                this.pick_area(event.event.position, event.bounds, window, cx);
            }));
        let segments = (0..6).map(|i| {
            let from = f64::from(i) * 60.;
            div()
                .h_full()
                .flex_1()
                .when(i == 0, |this| this.rounded_l_full())
                .when(i == 5, |this| this.rounded_r_full())
                .bg(linear_gradient(
                    90.,
                    linear_color_stop(pure(from), 0.),
                    linear_color_stop(pure(from + 60.), 1.),
                ))
        });
        let bar = div()
            .id("hue-bar")
            .test_support()
            .relative()
            .flex()
            .h(space(3.))
            .cursor_pointer()
            .children(segments)
            .child(measure(&self.bounds.hue))
            .child(
                thumb(16.).left(relative(f32::from(color.hue) / 255.)).top(relative(0.5)).bg(pure(degrees)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    this.pick_hue(event.position, this.bounds.hue.get(), window, cx);
                }),
            )
            .on_drag(DragHue, |_, _, _, cx| cx.new(|_| Empty))
            .on_drag_move(cx.listener(|this, event: &DragMoveEvent<DragHue>, window, cx| {
                this.pick_hue(event.event.position, event.bounds, window, cx);
            }));
        div().flex().flex_col().gap(space(3.)).child(area).child(bar).into_any_element()
    }

    fn pick_area(
        &mut self,
        at: Point<Pixels>,
        bounds: Bounds<Pixels>,
        window: &mut gpui_kit::Window,
        cx: &mut Context<Self>,
    ) {
        let (x, y) = place(at, bounds);
        self.pick_saturation_value(byte(x * 255.), byte((1. - y) * 255.), window, cx);
    }

    fn pick_hue(
        &mut self,
        at: Point<Pixels>,
        bounds: Bounds<Pixels>,
        window: &mut gpui_kit::Window,
        cx: &mut Context<Self>,
    ) {
        let (x, _) = place(at, bounds);
        self.pick_hue_value(byte(x * 255.), window, cx);
    }
}
