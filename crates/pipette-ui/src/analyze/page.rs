// SPDX-License-Identifier: GPL-2.0-or-later
//! The Analyze page (TypingAnalyticsView.tsx): one pane, or two side by side,
//! over a footer with the warning of a layout comparison, the split view's
//! switch and Back.

use gpui_kit::{
    AppContext as _, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription,
    TestSupportExt as _, Window, div,
};
use pipette_analyze::layout_comparison::skip_warning;
use pipette_analyze::tapping_term::ConnectedTappingTerm;

use super::ports::{AnalyzePorts, HubRequest};
use super::screen::{AnalyzeEvent, AnalyzeScreen};
use crate::components::{Button, ButtonVariant, RemStyled as _, Tooltip};
use crate::i18n::{Translate as _, catalog};
use crate::metrics::{REM_PX, TEXT_XS, space};
use crate::state::hub::analyze::AnalyzeRows;
use crate::theme::ActivePalette as _;

/// The narrowest window the two panes fit side by side in, in design pixels.
pub const SPLIT_MIN_WIDTH: f32 = 1280.;

pub enum PageEvent {
    /// Back was pressed.
    Back,
    /// The typing test was asked to show the run's keystroke timeline.
    OpenRunTimeline(String),
    Hub(HubRequest),
}

/// A pane with what the page hears from it.
type Pane = (Entity<AnalyzeScreen>, [Subscription; 2]);

pub struct AnalyzePage {
    ports: AnalyzePorts,
    first: Pane,
    second: Option<Pane>,
    split: bool,
    /// The keyboard of the second pane, kept while it is closed.
    second_uid: Option<String>,
    connected: Option<(String, ConnectedTappingTerm)>,
    /// What both panes show of the Hub.
    hub: Option<AnalyzeRows>,
}

impl EventEmitter<PageEvent> for AnalyzePage {}

impl AnalyzePage {
    /// The page on `uid`'s data, or else on the first keyboard with data.
    pub fn new(
        uid: Option<String>,
        ports: AnalyzePorts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let pane = cx.new(|cx| AnalyzeScreen::new(uid, ports.clone(), window, cx));
        let first = Self::follow(pane, cx);
        Self { ports, first, second: None, split: false, second_uid: None, connected: None, hub: None }
    }

    /// The footer is drawn from what the panes show.
    fn follow(pane: Entity<AnalyzeScreen>, cx: &mut Context<Self>) -> Pane {
        let observed = cx.observe(&pane, |_, _, cx| cx.notify());
        let asked = cx.subscribe(&pane, |_, _, event: &AnalyzeEvent, cx| match event {
            AnalyzeEvent::OpenRunTimeline(run_id) => cx.emit(PageEvent::OpenRunTimeline(run_id.clone())),
            AnalyzeEvent::Hub(request) => cx.emit(PageEvent::Hub(request.clone())),
            AnalyzeEvent::Keyboard(_) => {}
        });
        (pane, [observed, asked])
    }

    /// Reads again what a sync, or another writer, rewrote.
    pub fn sync_applied(&mut self, unit: &str, window: &mut Window, cx: &mut Context<Self>) {
        for (pane, _) in std::iter::once(&self.first).chain(&self.second) {
            pane.update(cx, |pane, cx| pane.sync_applied(unit, window, cx));
        }
    }

    pub fn first_pane(&self) -> &Entity<AnalyzeScreen> {
        &self.first.0
    }

    pub fn second_pane(&self) -> Option<&Entity<AnalyzeScreen>> {
        self.second.as_ref().map(|(pane, _)| pane)
    }

    /// How the Hub actions on saved conditions stand, for both panes.
    pub fn set_hub(&mut self, hub: Option<AnalyzeRows>, cx: &mut Context<Self>) {
        if self.hub == hub {
            return;
        }
        self.hub = hub;
        for (pane, _) in std::iter::once(&self.first).chain(&self.second) {
            let hub = self.hub.clone();
            pane.update(cx, |pane, cx| pane.set_hub(hub, cx));
        }
    }

    /// The TAPPING_TERM of the connected keyboard, for both panes.
    pub fn set_connected_term(
        &mut self,
        connected: Option<(String, ConnectedTappingTerm)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.connected == connected {
            return;
        }
        self.connected = connected;
        for pane in std::iter::once(&self.first).chain(&self.second) {
            let term = self.connected.clone();
            pane.0.update(cx, |pane, cx| pane.set_connected_term(term, window, cx));
        }
    }

    fn fits_two(window: &Window) -> bool {
        let zoom = window.rem_size().as_f32() / REM_PX;
        window.viewport_size().width.as_f32() / zoom >= SPLIT_MIN_WIDTH
    }

    /// Opens or closes the second pane as the switch and the window's width
    /// ask.
    fn lay_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = self.split && Self::fits_two(window);
        if wanted && self.second.is_none() {
            let uid = self.second_uid.clone();
            let ports = self.ports.clone();
            let connected = self.connected.clone();
            let hub = self.hub.clone();
            let pane = cx.new(|cx| {
                let mut pane = AnalyzeScreen::compare(uid, ports, window, cx);
                pane.set_connected_term(connected, window, cx);
                pane.set_hub(hub, cx);
                pane
            });
            self.second = Some(Self::follow(pane, cx));
            cx.notify();
        } else if !wanted && let Some((pane, _)) = self.second.take() {
            self.second_uid = pane.read(cx).uid().map(str::to_owned);
            cx.notify();
        }
    }

    fn toggle_split(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.split = !self.split;
        // The first time, the second pane starts on the first one's keyboard.
        if self.split && self.second_uid.is_none() {
            self.second_uid = self.first.0.read(cx).uid().map(str::to_owned);
        }
        self.lay_out(window, cx);
        cx.notify();
    }

    fn footer(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let fits = Self::fits_two(window);
        let split = self.second.is_some();
        let first = self.first.0.read(cx).skip_rate();
        let second = self.second_pane().and_then(|pane| pane.read(cx).skip_rate());
        let warning = SharedString::from(skip_warning(catalog(cx), first, second, split));
        let palette = cx.palette();
        let warning = div()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_color(palette.content_muted)
            .child(warning.clone())
            .id("analyze-skip-warning")
            .role(Role::Status)
            .aria_label(warning)
            .test_support();
        let variant = if split { ButtonVariant::StatusBarActive } else { ButtonVariant::StatusBarInactive };
        let toggle = Button::new("analyze-split-toggle", cx.t("analyze.splitView.toggle"))
            .variant(variant)
            .pressed(self.split)
            .disabled(!fits)
            .on_click(cx.listener(|this, _, window, cx| this.toggle_split(window, cx)))
            .into_any_element();
        let toggle = if fits {
            toggle
        } else {
            let why = cx.t("analyze.splitView.narrowWindow");
            Tooltip::new("analyze-split-toggle-tooltip", why, toggle).into_any_element()
        };
        let back = Button::new("analyze-back", cx.t("common.back"))
            .variant(ButtonVariant::StatusBarDanger)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(PageEvent::Back)));
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(space(2.))
            .border_top_rem(1.)
            .border_color(palette.edge)
            .bg(palette.surface_alt)
            .px(space(4.))
            .py(space(1.5))
            .text_size(TEXT_XS)
            .child(warning)
            .child(toggle)
            .child(back)
    }
}

impl Render for AnalyzePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The window may have narrowed or widened past the split's width.
        if (self.split && Self::fits_two(window)) != self.second.is_some() {
            cx.defer_in(window, Self::lay_out);
        }
        let column = |id: &'static str, pane: &Entity<AnalyzeScreen>| {
            div().flex_1().min_w_0().h_full().child(pane.clone()).id(id).test_support()
        };
        let first = column("analyze-pane-a", &self.first.0);
        let second = self.second_pane().map(|pane| column("analyze-pane-b", pane));
        div()
            .id("analyze-page")
            .test_support()
            .flex()
            .flex_col()
            .size_full()
            .bg(cx.palette().surface)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .gap(space(4.))
                    .px(space(8.))
                    .pt(space(8.))
                    .pb(space(4.))
                    .child(first)
                    .children(second),
            )
            .child(self.footer(window, cx))
    }
}
