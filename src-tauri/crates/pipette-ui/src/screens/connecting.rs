// SPDX-License-Identifier: GPL-2.0-or-later
//! The overlay while a keyboard is being opened (ConnectingOverlay.tsx).

use std::time::Duration;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    Animation, AnimationExt as _, Context, FontWeight, HighlightStyle, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _, StyledText,
    Subscription, Task, TestSupportExt as _, Window, div, pulsating_between, transparent_black,
};
use pipette_session::{ConnectStage, Connection, Device};

use super::spinner::spinner;
use super::tracked::tracked;
use crate::i18n::{Args, Translate as _};
use crate::metrics::{LINE_SM, LINE_XS, RADIUS, TEXT_SM, TEXT_XS, rem, space};
use crate::settings::sync::{SyncData, SyncState};
use crate::state::{app_state, settings_sync};
use crate::theme::ActivePalette as _;

/// How often the dots after "Connecting" grow.
const DOT_EVERY: Duration = Duration::from_millis(500);

pub(super) struct Connecting {
    dots: usize,
    _timer: Task<()>,
    _subscriptions: [Subscription; 3],
}

/// What the running sync has to say (`ConnectingOverlay`'s `syncProgress`
/// lines).
#[derive(Debug, Default, PartialEq)]
struct SyncLines {
    /// What is being synced.
    unit: Option<String>,
    /// How many of how many are done.
    count: Option<String>,
    /// A message key or a message, and whether it is an error rather than a
    /// partial result.
    problem: Option<(String, bool)>,
}

fn sync_lines(data: &SyncData) -> SyncLines {
    let Some(progress) = &data.progress else { return SyncLines::default() };
    let count = progress.current.zip(progress.total).map(|(current, total)| format!("{current} / {total}"));
    let is_error = match data.state {
        SyncState::Error => Some(true),
        SyncState::Partial => Some(false),
        _ => None,
    };
    let message = progress.message.clone().filter(|message| !message.is_empty());
    SyncLines { unit: progress.sync_unit.clone(), count, problem: message.zip(is_error) }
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
        let (session, layouts) = (app_state(cx).session.clone(), app_state(cx).layouts.clone());
        let sync = settings_sync::model(cx);
        let subscriptions = [
            cx.observe(&session, |_, _, cx| cx.notify()),
            cx.observe(&sync, |_, _, cx| cx.notify()),
            cx.observe(&layouts, |_, _, cx| cx.notify()),
        ];
        Self { dots: 0, _timer: timer, _subscriptions: subscriptions }
    }
}

impl Render for Connecting {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let snapshot = app_state(cx).session.read(cx).snapshot();
        let device = snapshot.connection.device();
        let mut sync = SyncLines::default();
        let upgrading = app_state(cx).layouts.read(cx).upgrading();
        let (title, progress) = match &snapshot.connection {
            // The saved layouts of the format before, after the connect.
            Connection::Connected { .. } if let Some((current, total)) = upgrading => {
                let args = Args::new().with("current", current as f64).with("total", total as f64);
                (None, Some(cx.t_args("loading.migratingEntry", &args)))
            }
            Connection::Connecting { stage: ConnectStage::Loading(phase), .. } => {
                (None, Some(cx.t(phase.key())))
            }
            Connection::Connected { .. } if let Some(phase) = snapshot.reading => {
                (None, Some(cx.t(phase.key())))
            }
            Connection::Connecting { stage: ConnectStage::Unlocking, .. } => (None, None),
            // The files and packs come from the cloud.
            stage => {
                let waits = matches!(
                    stage,
                    Connection::Connecting { stage: ConnectStage::Syncing | ConnectStage::PullingPacks, .. }
                );
                if waits && let Some(model) = settings_sync::existing(cx) {
                    sync = sync_lines(&model.read(cx).data(cx));
                }
                (Some(cx.t("sync.syncing")), sync.unit.clone().map(SharedString::from))
            }
        };
        // The dots still to come keep their room, so the word stays where it is.
        let room = if title.is_none() { ".".repeat(3 - self.dots) } else { String::new() };
        let title = title
            .unwrap_or_else(|| cx.t_args("app.connecting", &Args::new().with("dots", ".".repeat(self.dots))));
        // One run of text, so that its width does not round differently with
        // each dot.
        let unseen = HighlightStyle { color: Some(transparent_black()), ..HighlightStyle::default() };
        let line = format!("{title}{room}");
        let text = StyledText::new(line.clone()).with_highlights([(title.len()..line.len(), unseen)]);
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
                    .id("connecting-title")
                    .role(Role::Status)
                    .aria_label(title.clone())
                    .test_support()
                    .text_size(TEXT_SM)
                    .line_height(LINE_SM)
                    .text_color(palette.content_secondary)
                    .child(text),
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
            .child(fixed().text_color(palette.content_muted).children(sync.count))
            .children(sync.problem.map(|(message, is_error)| {
                div()
                    .text_size(TEXT_SM)
                    .line_height(LINE_SM)
                    .text_color(if is_error { palette.danger } else { palette.warning })
                    .child(cx.t(&message))
            }));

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

#[cfg(test)]
mod tests {
    use super::{SyncLines, sync_lines};
    use crate::settings::sync::{Progress, SyncData, SyncState};

    fn data(state: SyncState, current: Option<u32>, message: &str) -> SyncData {
        let progress = Progress {
            seq: 1,
            message: Some(message.to_owned()),
            sync_unit: Some("favorites/tapDance".to_owned()),
            current,
            total: Some(3),
        };
        SyncData { state, progress: Some(progress), ..SyncData::default() }
    }

    #[test]
    fn a_running_sync_names_its_target_and_count() {
        let lines = sync_lines(&data(SyncState::Syncing, Some(2), "Downloading"));
        let unit = Some("favorites/tapDance".to_owned());
        assert_eq!(lines, SyncLines { unit, count: Some("2 / 3".to_owned()), problem: None });
        assert_eq!(sync_lines(&data(SyncState::Syncing, None, "")).count, None);
        assert_eq!(sync_lines(&SyncData::default()), SyncLines::default());
    }

    #[test]
    fn a_failed_or_partial_sync_says_why() {
        for (state, is_error) in [(SyncState::Error, true), (SyncState::Partial, false)] {
            let lines = sync_lines(&data(state, Some(3), "sync.partialSync"));
            assert_eq!(lines.problem, Some(("sync.partialSync".to_owned(), is_error)));
        }
        assert_eq!(sync_lines(&data(SyncState::Synced, Some(3), "done")).problem, None);
    }
}
