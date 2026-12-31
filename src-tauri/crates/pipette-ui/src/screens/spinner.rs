// SPDX-License-Identifier: GPL-2.0-or-later
//! The connecting view's spinner (ConnectingOverlay.tsx): a pulsing ring, a
//! track with a turning quarter arc, and a keyboard in the middle. Sizes are
//! those of its 56px box.

use std::f32::consts::{FRAC_PI_2, TAU};
use std::time::Duration;

use gpui_kit::{
    Animation, AnimationExt as _, BorderStyle, Bounds, IntoElement, LineCap, ParentElement as _, PathBuilder,
    PathStyle, Pixels, Point, Rgba, StrokeOptions, Styled as _, Window, canvas, div, point, px, quad, size,
};

use crate::metrics::{rem, space};
use crate::theme::Palette;
use crate::theme::color::with_alpha;

/// The box the spinner is drawn in, in rem pixels.
const BOX: f32 = 56.;
const PULSE: Duration = Duration::from_secs(2);
const TURN: Duration = Duration::from_millis(1200);

/// A circle's point at `angle`, clockwise from the right.
fn around(centre: Point<Pixels>, radius: Pixels, angle: f32) -> Point<Pixels> {
    point(centre.x + radius * angle.cos(), centre.y + radius * angle.sin())
}

/// Strokes the circle of `radius` from `start` over `sweep` (at most a half
/// turn per part), with round ends.
fn arc(
    window: &mut Window,
    centre: Point<Pixels>,
    radius: Pixels,
    width: Pixels,
    (start, sweep): (f32, f32),
    color: Rgba,
) {
    let style = StrokeOptions { line_width: width.into(), line_cap: LineCap::Round, ..Default::default() };
    let mut path = PathBuilder::stroke(width).with_style(PathStyle::Stroke(style));
    path.move_to(around(centre, radius, start));
    let parts = (sweep / (TAU / 4.)).ceil().max(1.);
    let radii = point(radius, radius);
    let mut part = 1.;
    while part <= parts {
        let to = around(centre, radius, start + sweep * part / parts);
        path.arc_to(radii, px(0.), false, true, to);
        part += 1.;
    }
    match path.build() {
        Ok(path) => window.paint_path(path, color),
        Err(err) => log::warn!("The spinner could not be drawn: {err}"),
    }
}

/// The track and its quarter arc, `turn` of a turn on.
fn ring(palette_track: Rgba, palette_arc: Rgba, turn: f32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window, _| {
            let unit = bounds.size.width / BOX;
            let (centre, radius, width) = (bounds.center(), unit * 24., unit * 2.5);
            arc(window, centre, radius, width, (0., TAU), palette_track);
            arc(window, centre, radius, width, (turn * TAU - FRAC_PI_2, TAU / 4.), palette_arc);
        },
    )
    .absolute()
    .size_full()
}

/// A keyboard 20px wide, on a 24px grid.
fn keyboard_glyph(color: Rgba) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window, _| {
            let unit = bounds.size.width / 24.;
            let at = |x: f32, y: f32| bounds.origin + point(unit * x, unit * y);
            let rect = |x: f32, y: f32, w: f32, h: f32| Bounds::new(at(x, y), size(unit * w, unit * h));
            let none = with_alpha(color, 0.);
            window.paint_quad(quad(
                rect(1.25, 5.25, 21.5, 13.5),
                unit * 2.75,
                none,
                unit * 1.5,
                color,
                BorderStyle::Solid,
            ));
            let dot = |x: f32| quad(rect(x - 1., 9., 2., 2.), unit, color, px(0.), none, BorderStyle::Solid);
            for x in [6., 10., 14., 18.] {
                window.paint_quad(dot(x));
            }
            let bar = rect(7.25, 13.25, 9.5, 1.5);
            window.paint_quad(quad(bar, unit * 0.75, color, px(0.), none, BorderStyle::Solid));
        },
    )
    .size_full()
}

pub(super) fn spinner(palette: &Palette) -> impl IntoElement + use<> {
    let (accent, track) = (palette.accent, palette.edge_subtle);
    let arc_color = with_alpha(accent, 0.5);
    let glyph = with_alpha(palette.content_muted, 0.5);
    // `animate-pulse-ring`: it grows from 0.8 to 1.15 while it fades, then
    // shrinks back unseen.
    let pulse = div()
        .absolute()
        .rounded_full()
        .border_1()
        .border_color(with_alpha(accent, 0.15))
        .with_animation("connecting-pulse", Animation::new(PULSE).repeat(), |ring, delta| {
            let eased = |t: f32| t * t * (3. - 2. * t);
            let (scale, opacity) = if delta < 0.5 {
                let t = eased(delta * 2.);
                (0.8 + 0.35 * t, 0.6 * (1. - t))
            } else {
                (1.15 - 0.35 * eased((delta - 0.5) * 2.), 0.)
            };
            let side = BOX * scale;
            let inset = rem((BOX - side) / 2.);
            ring.top(inset).left(inset).size(rem(side)).opacity(opacity)
        });
    let turning = div().absolute().size_full().with_animation(
        "connecting-turn",
        Animation::new(TURN).repeat(),
        move |turning, delta| turning.child(ring(track, arc_color, delta)),
    );
    div()
        .relative()
        .size(space(14.))
        .flex()
        .items_center()
        .justify_center()
        .child(pulse)
        .child(turning)
        .child(div().size(space(5.)).child(keyboard_glyph(glyph)))
}
