// SPDX-License-Identifier: GPL-2.0-or-later
//! The overlay while a keyboard is being opened (ConnectingOverlay.tsx).

use std::time::Duration;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    Animation, AnimationExt as _, Context, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, Subscription, Task, TestSupportExt as _, Window, div,
    pulsating_between,
};
use pipette_session::{ConnectStage, Connection, Device};

use super::spinner::spinner;
use super::tracked::tracked;
use crate::i18n::{Args, Translate as _};
use crate::metrics::{LINE_SM, LINE_XS, RADIUS, TEXT_SM, TEXT_XS, rem, space};
use crate::state::app_state;
use crate::theme::ActivePalette as _;

/// How often the dots after "Connecting" grow.
const DOT_EVERY: Duration = Duration::from_millis(500);

pub(super) struct Connecting {
    dots: usize,
    _timer: Task<()>,
    _session: Subscription,
}

fn device_id(device: &Device) -> String {
    format!("{:04x}:{:04x}", device.info.vendor_id, device.info.product_id)
}

impl Connecting {
    pub(super) fn new(cx: &mut Context<Self>) -> Self {
        let timer = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(DOT_EVERY).await;
                let grown = this.update(cx, |this, cx| {
                    this.dots = (this.dots + 1) % 4;
                    cx.notify();
                });
                if grown.is_err() {
                    break;
                }
            }
        });
        let session = app_state(cx).session.clone();
        let session = cx.observe(&session, |_, _, cx| cx.notify());
        Self { dots: 0, _timer: timer, _session: session }
    }
}

impl Render for Connecting {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let snapshot = app_state(cx).session.read(cx).snapshot();
        let device = snapshot.connection.device();
        let (title, progress) = match &snapshot.connection {
            Connection::Connecting { stage: ConnectStage::Loading(phase), .. } => {
                (None, Some(cx.t(phase.key())))
            }
            Connection::Connecting { stage: ConnectStage::Unlocking, .. } => (None, None),
            // The files and packs come from the cloud.
            _ => (Some(cx.t("sync.syncing")), None),
        };
        let title = title
            .unwrap_or_else(|| cx.t_args("app.connecting", &Args::new().with("dots", ".".repeat(self.dots))));
        let mono = cx.theme().mono_font_family.clone();
        let name = device.map(|d| d.info.product_name.clone()).filter(|n| !n.is_empty());
        let id = device.map(device_id);

        // A line's height is kept while it says nothing, so nothing moves.
        let fixed = || div().h(LINE_XS).text_size(TEXT_XS).line_height(LINE_XS);
        let lines = div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(space(2.))
            .min_h(space(28.))
            .max_w(rem(320.))
            .child(
                div()
                    .text_size(TEXT_SM)
                    .line_height(LINE_SM)
                    .text_color(palette.content_secondary)
                    .child(title),
            )
            .child(fixed().text_color(palette.content_muted).children(progress))
            .children(name.map(|name| {
                div()
                    .max_w_full()
                    .truncate()
                    .font_family(mono.clone())
                    .text_size(TEXT_SM)
                    .line_height(LINE_SM)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.content)
                    .child(name)
            }))
            .children(id.map(|id| {
                div()
                    .font_family(mono.clone())
                    .text_size(TEXT_XS)
                    .line_height(LINE_XS)
                    .text_color(palette.content_muted)
                    // `tracking-wide`: 0.025em of the text's 12px.
                    .child(tracked(&id, rem(0.3)))
            }))
            .child(fixed());

        let bar =
            div().w(space(48.)).h(space(1.)).rounded(RADIUS).overflow_hidden().bg(palette.surface_dim).child(
                div().h_full().w(gpui_kit::relative(0.6)).rounded(RADIUS).bg(palette.accent).with_animation(
                    "connecting-bar",
                    Animation::new(Duration::from_secs(2)).repeat().with_easing(pulsating_between(0.5, 1.)),
                    |bar, opacity| bar.opacity(opacity),
                ),
            );

        div()
            .id("connecting-overlay")
            .test_support()
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(palette.surface)
            .text_color(palette.content)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(space(7.))
                    .child(spinner(&palette))
                    .child(lines)
                    .child(bar),
            )
    }
}
