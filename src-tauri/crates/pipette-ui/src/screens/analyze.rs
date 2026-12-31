// SPDX-License-Identifier: GPL-2.0-or-later
//! The Analyze page in the window: made over the app's data when the model
//! asks for it ([`AnalyzeModel`]) and dropped when it does not, and told what
//! happens outside it, the connected keyboard and the merges of a sync.

use std::sync::Arc;

use gpui_kit::{
    App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    Subscription, Window, div,
};
use pipette_analyze::tapping_term::ConnectedTappingTerm;
use pipette_keyboard_data::qmk_settings::resolve_tapping_term;
use pipette_session::{Mode, SystemClock};
use pipette_stats::LocalZone;
use pipette_stats::locale::Locale;

use crate::analyze::{AnalyzePage, AnalyzePorts, Backend, HubRequest, PageEvent, SessionSettings};
use crate::state::hub;
use crate::state::hub::analyze::{AnalyzeAction, ask_analyze_upload};
use crate::state::{AnalyzeModel, AnalyzeSyncApplied, analyze_model, app_state};

/// The uid of no keyboard.
const EMPTY_UID: &str = "0x0";

/// The locale numbers are grouped by, the system's.
fn system_locale() -> Locale {
    Locale::from_tag(system_tag().as_deref().unwrap_or("en-US"))
}

/// The user's preferred language, as a web view goes by.
#[cfg(any(target_os = "windows", target_os = "macos"))]
fn system_tag() -> Option<String> {
    sys_locale::get_locale()
}

/// The environment's locale for numbers.
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn system_tag() -> Option<String> {
    let set = |name| std::env::var(name).ok().filter(|value: &String| !value.is_empty());
    set("LC_ALL").or_else(|| set("LC_NUMERIC")).or_else(|| set("LANG"))
}

fn ports(cx: &gpui_kit::App) -> Option<AnalyzePorts> {
    let state = app_state(cx);
    let app = state.backend();
    let runtime = app.runtime()?;
    let backend = Arc::new(Backend::of(&app.services, runtime).tracking(app.writes().clone()));
    Some(AnalyzePorts {
        conditions: backend.clone(),
        services: backend,
        settings: Arc::new(SessionSettings(app.session.clone())),
        clock: Arc::new(SystemClock::default()),
        zone: LocalZone::system(),
        locale: system_locale(),
    })
}

/// The TAPPING_TERM of the connected keyboard; a file or a definition alone
/// has none to go by.
fn connected_term(cx: &gpui_kit::App) -> Option<(String, ConnectedTappingTerm)> {
    let snapshot = app_state(cx).session.read(cx).handle().snapshot();
    let keyboard = snapshot.keyboard.as_ref()?;
    let uid = keyboard.uid();
    if snapshot.connection.mode() != Some(Mode::Device) || uid.is_empty() || uid == EMPTY_UID {
        return None;
    }
    let term = resolve_tapping_term(Some(&keyboard.data.qmk_settings_values));
    Some((uid, ConnectedTappingTerm { term_ms: f64::from(term.term_ms), reported: term.reported }))
}

struct Open {
    page: Entity<AnalyzePage>,
    _events: [Subscription; 2],
}

/// Passes what the page asks of the Hub on to it.
fn ask_hub(request: HubRequest, cx: &mut App) {
    let hub = hub::model(cx);
    match request {
        HubRequest::Publish { uid, id, post, current } => {
            ask_analyze_upload(hub, uid, id, post, current.as_ref(), cx);
        }
        HubRequest::Remove { uid, id } => {
            hub.update(cx, |hub, cx| hub.run_analyze(uid, id, AnalyzeAction::Remove, cx));
        }
        HubRequest::Deleted { uid, link } => {
            hub.update(cx, |hub, cx| hub.drop_analyze_post(uid, link, cx));
        }
    }
}

pub(super) struct AnalyzePane {
    model: Entity<AnalyzeModel>,
    open: Option<Open>,
    _subscriptions: [Subscription; 3],
}

impl AnalyzePane {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model = analyze_model(cx);
        let session = app_state(cx).session.clone();
        let subscriptions = [
            cx.observe_in(&model, window, |this, _, window, cx| this.follow(window, cx)),
            cx.observe_in(&session, window, |this, _, window, cx| this.follow(window, cx)),
            cx.subscribe_in(&model, window, |this, _, event: &AnalyzeSyncApplied, window, cx| {
                if let Some(open) = &this.open {
                    open.page.update(cx, |page, cx| page.sync_applied(&event.0, window, cx));
                }
            }),
        ];
        let mut pane = Self { model, open: None, _subscriptions: subscriptions };
        pane.follow(window, cx);
        pane
    }

    /// Whether there is a page to show.
    pub(super) fn shown(&self) -> bool {
        self.open.is_some()
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let snapshot = app_state(cx).session.read(cx).handle().snapshot();
        if !self.model.read(cx).shown(&snapshot) {
            if self.open.take().is_some() {
                cx.notify();
            }
            return;
        }
        if self.open.is_none() {
            let Some(ports) = ports(cx) else { return };
            // Opened over a keyboard, on its data.
            let uid = snapshot.keyboard.as_ref().map(|k| k.uid()).filter(|uid| uid != EMPTY_UID);
            let page = cx.new(|cx| AnalyzePage::new(uid, ports, window, cx));
            let events = cx.subscribe(&page, |this, _, event: &PageEvent, cx| match event {
                PageEvent::Back => this.model.update(cx, |model, cx| model.back(cx)),
                PageEvent::OpenRunTimeline(run_id) => {
                    let run_id = run_id.clone();
                    this.model.update(cx, |model, cx| model.open_timeline(run_id, cx));
                }
                PageEvent::Hub(request) => ask_hub(request.clone(), cx),
            });
            let hub = hub::model(cx);
            let followed = cx.observe(&hub, |this, hub, cx| {
                let rows = hub.read(cx).analyze_rows();
                if let Some(open) = &this.open {
                    open.page.update(cx, |page, cx| page.set_hub(Some(rows), cx));
                }
            });
            let rows = hub.read(cx).analyze_rows();
            page.update(cx, |page, cx| page.set_hub(Some(rows), cx));
            self.open = Some(Open { page, _events: [events, followed] });
            cx.notify();
        }
        let term = connected_term(cx);
        if let Some(open) = &self.open {
            open.page.update(cx, |page, cx| page.set_connected_term(term, window, cx));
        }
    }
}

impl Render for AnalyzePane {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().children(self.open.as_ref().map(|open| open.page.clone()))
    }
}
