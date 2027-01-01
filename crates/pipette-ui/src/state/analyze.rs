// SPDX-License-Identifier: GPL-2.0-or-later
//! Whether the Analyze page is shown and where it was opened from, which Back
//! returns to (the analytics part of `use-view-mode-routing.ts`). It holds no
//! window: the page stays asked for while none is open.

use gpui_kit::{App, AppContext as _, Context, Entity, EventEmitter, Global, Subscription};
use pipette_session::{ConnectStage, Connection, Snapshot};

use super::app_state;
use super::typing::{TypingView, typing_model};

/// Where the page was opened from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnalyzeOrigin {
    /// The Analyze tab of the device list.
    DeviceList,
    /// The status bar under the keymap editor.
    Editor,
    /// The status bar under the typing test.
    Test,
    /// The menu of the typing view.
    TypingView,
}

/// Whether the keyboard list is on screen, and not a connected view.
fn on_device_list(snapshot: &Snapshot) -> bool {
    matches!(
        snapshot.connection,
        Connection::Disconnected | Connection::Connecting { stage: ConnectStage::Opening, .. }
    )
}

pub struct AnalyzeModel {
    origin: Option<AnalyzeOrigin>,
    /// The run whose timeline the typing test is to open once it is shown.
    timeline: Option<String>,
    _session: Subscription,
}

/// A sync merge or another writer rewrote the local files of a unit.
pub struct AnalyzeSyncApplied(pub String);

impl EventEmitter<AnalyzeSyncApplied> for AnalyzeModel {}

struct Analyze(Entity<AnalyzeModel>);

impl Global for Analyze {}

pub(super) fn init(cx: &mut App) {
    let session = app_state(cx).session.clone();
    let model = cx.new(|cx| {
        let subscription = cx.observe(&session, |this: &mut AnalyzeModel, session, cx| {
            let snapshot = session.read(cx).handle().snapshot();
            let listed = on_device_list(&snapshot);
            // The tab of the device list goes with the list.
            if this.origin == Some(AnalyzeOrigin::DeviceList) && !listed {
                this.origin = None;
                cx.notify();
            }
            if listed {
                this.timeline = None;
            }
        });
        AnalyzeModel { origin: None, timeline: None, _session: subscription }
    });
    cx.set_global(Analyze(model));
}

/// The model; [`super::init`] must have run.
pub fn analyze_model(cx: &App) -> Entity<AnalyzeModel> {
    cx.global::<Analyze>().0.clone()
}

/// Tells an open page of a rewritten unit.
pub(super) fn sync_applied(unit: &str, cx: &mut App) {
    let unit = unit.to_owned();
    analyze_model(cx).update(cx, |_, cx| cx.emit(AnalyzeSyncApplied(unit)));
}

impl AnalyzeModel {
    pub fn origin(&self) -> Option<AnalyzeOrigin> {
        self.origin
    }

    /// Whether the page is to be shown over what `snapshot` would show.
    pub fn shown(&self, snapshot: &Snapshot) -> bool {
        match self.origin {
            None => false,
            Some(AnalyzeOrigin::DeviceList) => on_device_list(snapshot),
            // A lost keyboard shows the list; the page comes back with one.
            Some(_) => !on_device_list(snapshot),
        }
    }

    /// Opens the page. Opened over a keyboard it leaves the typing views and
    /// the key tester for the editor, whose keys are recorded again.
    pub fn open(&mut self, origin: AnalyzeOrigin, cx: &mut Context<Self>) {
        if origin != AnalyzeOrigin::DeviceList {
            typing_model(cx).update(cx, |typing, cx| typing.exit_view(cx));
            let state = app_state(cx);
            let (session, editor) = (state.session.clone(), state.editor.clone());
            session.read(cx).commands().set_matrix_tester(false);
            // The keymap under the page is shown anew on the way back.
            editor.update(cx, |editor, cx| {
                editor.deselect(cx);
                editor.reset_pack_tab(cx);
            });
        }
        self.origin = Some(origin);
        self.timeline = None;
        cx.notify();
    }

    /// Back: to the view the page was opened from.
    pub fn back(&mut self, cx: &mut Context<Self>) {
        let view = match self.origin.take() {
            Some(AnalyzeOrigin::Test) => Some(TypingView::Test),
            Some(AnalyzeOrigin::TypingView) => Some(TypingView::ViewOnly),
            Some(AnalyzeOrigin::Editor | AnalyzeOrigin::DeviceList) | None => None,
        };
        if let Some(view) = view {
            typing_model(cx).update(cx, |typing, cx| typing.enter_view(view, cx));
        }
        cx.notify();
    }

    /// Leaves the page for the typing test, with the history's timeline of
    /// the run `run_id` open.
    pub fn open_timeline(&mut self, run_id: String, cx: &mut Context<Self>) {
        self.origin = None;
        self.timeline = Some(run_id);
        typing_model(cx).update(cx, |typing, cx| typing.enter_view(TypingView::Test, cx));
        cx.notify();
    }

    /// The run whose timeline the typing test is to open, once.
    pub fn take_timeline(&mut self) -> Option<String> {
        self.timeline.take()
    }
}
