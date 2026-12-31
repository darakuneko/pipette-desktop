// SPDX-License-Identifier: GPL-2.0-or-later
//! The tooltip under the pointer over a chart, with the marks of the row it
//! is about. It is a view of its own: a pointer move changes only it.

use std::time::Duration;

use gpui_kit::{
    AnyElement, Bounds, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, Point, Render, Rgba, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Task,
    TestSupportExt as _, Window, anchored, deferred, div, point, prelude::*,
};
use pipette_analyze::chart::Tooltip;

use crate::components::RemStyled as _;
use crate::metrics::{LINE_XS, RADIUS, TEXT_XS, rem, space, to_pixels};
use crate::theme::{ActivePalette as _, color::with_alpha};

/// The radius of the mark on a hovered point, in design pixels.
const ACTIVE_DOT: f32 = 5.;
/// The gap between the pointer and the bubble.
const OFFSET: f32 = 10.;
const PRIORITY: usize = 900;

/// What a chart shows for the row under the pointer.
pub struct Hover {
    /// The chart it is about, which alone takes it away again.
    pub owner: SharedString,
    pub row: usize,
    /// Where the pointer was when it came to the row.
    pub at: Point<Pixels>,
    pub tooltip: Tooltip,
    pub dots: Vec<(Point<Pixels>, Rgba)>,
    /// The area of the row, shaded.
    pub cursor: Option<Bounds<Pixels>>,
}

#[derive(Default)]
pub struct ChartTip {
    hover: Option<Hover>,
    /// A bubble that is about to open: its chart, row and timer.
    pending: Option<(SharedString, usize, Task<()>)>,
}

impl ChartTip {
    /// Whether the bubble of `row` of `owner` is shown or about to be.
    pub fn is_at(&self, owner: &str, row: usize) -> bool {
        self.hover.as_ref().is_some_and(|h| h.owner == owner && h.row == row)
            || self.pending.as_ref().is_some_and(|(o, r, _)| *o == owner && *r == row)
    }

    pub fn show(&mut self, hover: Hover, cx: &mut Context<Self>) {
        self.pending = None;
        self.hover = Some(hover);
        cx.notify();
    }

    /// Shows `hover` once the pointer has stayed on its row for `delay`; the
    /// bubble shown until now closes at once.
    pub fn show_after(&mut self, hover: Hover, delay: Duration, cx: &mut Context<Self>) {
        if self.hover.take().is_some() {
            cx.notify();
        }
        let (owner, row) = (hover.owner.clone(), hover.row);
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            this.update(cx, |this, cx| this.show(hover, cx)).ok();
        });
        self.pending = Some((owner, row, timer));
    }

    pub fn is_owned_by(&self, owner: &str) -> bool {
        self.hover.as_ref().is_some_and(|h| h.owner == owner)
            || self.pending.as_ref().is_some_and(|(o, ..)| *o == owner)
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.pending = None;
        if self.hover.take().is_some() {
            cx.notify();
        }
    }
}

/// The rows of the tooltip as one text.
fn read_out(tooltip: &Tooltip) -> String {
    let rows = tooltip.rows.iter().map(|row| format!("{}: {}", row.label, row.value));
    tooltip.header.iter().cloned().chain(rows).chain(tooltip.footer.clone()).collect::<Vec<_>>().join("\n")
}

fn floating(at: Point<Pixels>, priority: usize, child: impl IntoElement) -> AnyElement {
    deferred(anchored().position(at).child(child)).with_priority(priority).into_any_element()
}

impl Render for ChartTip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let mut layer = div().absolute().size_0();
        let Some(hover) = &self.hover else { return layer };
        if let Some(area) = hover.cursor {
            let shade = with_alpha(palette.content, 0.08);
            let shade = div().w(area.size.width).h(area.size.height).bg(shade);
            layer = layer.child(floating(area.origin, PRIORITY, shade));
        }
        let radius = to_pixels(ACTIVE_DOT, window);
        for &(center, color) in &hover.dots {
            let mark = div().size(rem(ACTIVE_DOT * 2.)).rounded_full().bg(color);
            layer = layer.child(floating(center - point(radius, radius), PRIORITY + 1, mark));
        }

        let tooltip = &hover.tooltip;
        let muted = palette.content_secondary;
        let body = div()
            .id("analyze-chart-tip")
            .test_support()
            .role(Role::Tooltip)
            .aria_label(read_out(tooltip))
            .flex()
            .flex_col()
            .px(space(2.))
            .py(space(1.))
            .rounded(RADIUS)
            .border_rem(1.)
            .border_color(palette.edge)
            .bg(palette.surface)
            .text_size(TEXT_XS)
            .line_height(LINE_XS)
            .text_color(palette.content)
            // A header alone is the whole text, not a title over rows.
            .children(tooltip.header.clone().map(|header| {
                div().when(!tooltip.rows.is_empty(), |this| this.text_color(muted)).child(header)
            }))
            .children(tooltip.rows.iter().map(|row| {
                div()
                    .flex()
                    .gap(space(1.))
                    .child(format!("{}:", row.label))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(row.value.clone()))
            }))
            .children(
                tooltip.footer.clone().map(|footer| div().mt(space(1.)).text_color(muted).child(footer)),
            );
        let offset = to_pixels(OFFSET, window);
        let at = hover.at + point(offset, offset);
        layer.child(
            deferred(anchored().position(at).snap_to_window_with_margin(to_pixels(8., window)).child(body))
                .with_priority(PRIORITY + 2),
        )
    }
}
