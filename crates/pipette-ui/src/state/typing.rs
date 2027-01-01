// SPDX-License-Identifier: GPL-2.0-or-later
//! Which view of the open keyboard the user is in, the editor, the typing
//! test or the typing view, and how it is entered and left
//! (`use-view-mode-routing.ts` and the lock effects of `useInputModes.ts`).
//! It holds no window: it stays while none is open.
//!
//! A typing view needs an unlocked keyboard. Entering one asks for the
//! unlock, a lock or a lost keyboard leaves it, and leaving never asks. The
//! keyboard's stored `viewMode` is restored once each time it is opened.

use gpui_kit::{App, AppContext as _, Context, Entity, EventEmitter, Global, Subscription};
use pipette_js_json::{Object, Value};
use pipette_session::{Mode, Snapshot};

use super::analyze::analyze_model;
use super::app_state;
use super::appearance::AppearanceModel;
use super::session::SessionModel;
use crate::typing_test::TypingCloser;

/// What is on screen for an open keyboard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TypingView {
    #[default]
    Editor,
    Test,
    /// The typing view: the keyboard alone.
    ViewOnly,
}

/// Why the unlock a view waits for was asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Waiting {
    /// A button, or a window opened again.
    Asked,
    /// The stored view of a keyboard just opened.
    Restoring,
}

pub struct TypingModel {
    session: Entity<SessionModel>,
    appearance: Entity<AppearanceModel>,
    /// The view the user is in, shown once the keyboard is unlocked.
    view: TypingView,
    waiting: Option<Waiting>,
    /// Entered after an unlock it waited for: a test then counts down.
    waited: bool,
    /// The user chose the view, so it is stored once shown.
    store: bool,
    /// The keyboard, by its connection and uid.
    keyboard: Option<(u64, String)>,
    /// Its stored view has been restored.
    restored: bool,
    /// The panes that can show the view: none while no window is open.
    panes: usize,
    /// Ends the part of the screen that is open.
    closer: Option<TypingCloser>,
    /// Whether the open screen's test is running.
    running: bool,
    /// What the views were last told: the view shown and the one waited for.
    told: (TypingView, bool),
    _session: Subscription,
}

/// A sync merge rewrote the local files of a unit, which an open screen may
/// have read.
pub(crate) struct SyncApplied(pub String);

impl EventEmitter<SyncApplied> for TypingModel {}

struct Typing(Entity<TypingModel>);

impl Global for Typing {}

pub(super) fn init(cx: &mut App) {
    let state = app_state(cx);
    let (session, appearance) = (state.session.clone(), state.appearance.clone());
    let model = cx.new(|cx| {
        let subscription = cx.observe(&session, |this: &mut TypingModel, _, cx| this.follow(cx));
        let mut model = TypingModel {
            session,
            appearance,
            view: TypingView::Editor,
            waiting: None,
            waited: false,
            store: false,
            keyboard: None,
            restored: false,
            panes: 0,
            closer: None,
            running: false,
            told: (TypingView::Editor, false),
            _session: subscription,
        };
        model.follow(cx);
        model
    });
    cx.set_global(Typing(model));
}

/// The model; [`super::init`] must have run.
pub fn typing_model(cx: &App) -> Entity<TypingModel> {
    cx.global::<Typing>().0.clone()
}

/// Tells the open screen of a sync merge.
pub(super) fn sync_applied(unit: &str, cx: &mut App) {
    let model = typing_model(cx);
    let unit = unit.to_owned();
    model.update(cx, |_, cx| cx.emit(SyncApplied(unit)));
}

/// Ends the open screen's part before the quit ends the session, so that what
/// it keeps is written by the quit's deadline.
pub(super) fn before_quit(cx: &mut App) {
    if let Some(typing) = cx.try_global::<Typing>() {
        let model = typing.0.clone();
        model.update(cx, |model, _| model.close_screen());
    }
}

/// The open keyboard of a device, with its connection.
fn device_keyboard(snapshot: &Snapshot) -> Option<(u64, String)> {
    let keyboard = snapshot.keyboard.as_ref()?;
    (snapshot.connection.mode() == Some(Mode::Device)).then(|| (snapshot.generation, keyboard.uid()))
}

fn unlocked(snapshot: &Snapshot) -> bool {
    snapshot.keyboard.as_ref().is_some_and(|k| k.unlocked())
}

/// Whether the keyboard has the matrix the typing views watch.
fn has_matrix(snapshot: &Snapshot) -> bool {
    let mode = snapshot.connection.mode();
    mode.zip(snapshot.keyboard.as_ref()).is_some_and(|(mode, k)| k.capabilities(mode).matrix_tester)
}

impl TypingModel {
    /// What is on screen.
    pub fn shown(&self, cx: &App) -> TypingView {
        let snapshot = self.session.read(cx).handle().snapshot();
        let ready = device_keyboard(&snapshot).is_some() && unlocked(&snapshot) && has_matrix(&snapshot);
        if ready { self.view } else { TypingView::Editor }
    }

    /// Whether a test entered now is to count down: it waited for an unlock.
    pub(crate) fn waited(&self) -> bool {
        self.waited
    }

    /// The keyboard's stored flag of the typing view, which a lock leaves
    /// set: the View button then leaves it without an unlock.
    pub(crate) fn stored_view_only(&self, cx: &App) -> bool {
        let snapshot = self.session.read(cx).snapshot();
        snapshot.settings.as_ref().is_some_and(|s| s.prefs.typing_test_view_only)
    }

    fn write(&self, uid: &str, fields: &[(&str, Value)], cx: &App) {
        let mut patch = Object::new();
        for (key, value) in fields {
            patch.insert(*key, value.clone());
        }
        // The session logs a write that fails.
        drop(self.session.read(cx).handle().patch_settings(uid, patch));
    }

    fn set_view_only_flag(&self, on: bool, cx: &App) {
        if let Some((_, uid)) = &self.keyboard {
            self.write(uid, &[("typingTestViewOnly", Value::Bool(on))], cx);
        }
    }

    /// Stores a setting of the window in the typing view.
    pub(crate) fn save_view_setting(&self, key: &str, value: Value, cx: &App) {
        if let Some((_, uid)) = &self.keyboard {
            self.write(uid, &[(key, value)], cx);
        }
    }

    fn set_stored_view(&self, mode: &str, cx: &App) {
        if let Some((_, uid)) = &self.keyboard {
            self.write(uid, &[("viewMode", Value::from(mode))], cx);
        }
    }

    pub(crate) fn close_screen(&mut self) {
        self.running = false;
        if let Some(closer) = self.closer.take() {
            closer.close();
        }
    }

    /// Whether a test is running on screen.
    pub(crate) fn running(&self) -> bool {
        self.running
    }

    pub(crate) fn set_running(&mut self, running: bool, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.running, running) != running {
            cx.notify();
        }
    }

    /// Takes the screen a pane opened, ending the one before it first, so
    /// that the earlier one cannot take the session out of the new one's
    /// mode.
    pub(crate) fn screen_opened(&mut self, closer: TypingCloser) {
        self.close_screen();
        self.closer = Some(closer);
    }

    /// Shows the view once the keyboard is unlocked, asking for that first.
    fn enter(&mut self, view: TypingView, why: Waiting, cx: &mut Context<Self>) {
        self.view = view;
        let snapshot = self.session.read(cx).handle().snapshot();
        if unlocked(&snapshot) {
            self.waiting = None;
            self.waited = false;
            self.entered(cx);
        } else {
            self.waiting = Some(why);
            self.session.read(cx).handle().on(&snapshot).request_unlock(false);
        }
        self.changed(cx);
    }

    /// The view is shown now: what the user chose is stored.
    fn entered(&mut self, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.store) {
            return;
        }
        match self.view {
            TypingView::Test => {
                self.set_stored_view("typingTest", cx);
                if self.stored_view_only(cx) {
                    self.set_view_only_flag(false, cx);
                }
            }
            TypingView::ViewOnly => {
                self.set_stored_view("typingView", cx);
                self.set_view_only_flag(true, cx);
            }
            TypingView::Editor => {}
        }
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        self.close_screen();
        self.view = TypingView::Editor;
        self.waiting = None;
        self.store = false;
        self.changed(cx);
    }

    /// Enters a typing view as a button does, and stores it once shown.
    pub(crate) fn enter_view(&mut self, view: TypingView, cx: &mut Context<Self>) {
        self.store = true;
        self.enter(view, Waiting::Asked, cx);
    }

    /// The Test button.
    pub fn toggle_test(&mut self, cx: &mut Context<Self>) {
        if self.shown(cx) == TypingView::Test {
            self.leave(cx);
            self.set_stored_view("editor", cx);
        } else {
            self.store = true;
            self.enter(TypingView::Test, Waiting::Asked, cx);
        }
    }

    /// The View button. It leaves a view a lock has ended too.
    pub fn toggle_view(&mut self, cx: &mut Context<Self>) {
        if self.view == TypingView::ViewOnly && self.waiting.is_none() || self.stored_view_only(cx) {
            self.exit_view(cx);
        } else {
            self.store = true;
            self.enter(TypingView::ViewOnly, Waiting::Asked, cx);
        }
    }

    /// Leaves the typing view for the editor.
    pub fn exit_view(&mut self, cx: &mut Context<Self>) {
        self.leave(cx);
        self.set_stored_view("editor", cx);
        self.set_view_only_flag(false, cx);
    }

    /// A pane can show the view: the window was opened. A view that was on
    /// when it closed comes back, with its unlock if the keyboard has locked
    /// since.
    pub(crate) fn pane_opened(&mut self, cx: &mut Context<Self>) {
        self.panes += 1;
        let snapshot = self.session.read(cx).handle().snapshot();
        // Nothing is asked for while the unlock status is unknown.
        let known = snapshot.keyboard.as_ref().is_some_and(|k| k.unlocked() || k.unlock_status_known());
        if self.view != TypingView::Editor && self.waiting.is_none() && known {
            self.enter(self.view, Waiting::Asked, cx);
        }
    }

    pub(crate) fn pane_closed(&mut self, cx: &mut Context<Self>) {
        self.panes = self.panes.saturating_sub(1);
        if self.panes == 0 {
            self.close_screen();
            self.changed(cx);
        }
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        let snapshot = self.session.read(cx).handle().snapshot();
        let keyboard = device_keyboard(&snapshot);
        if keyboard != self.keyboard {
            if self.view == TypingView::ViewOnly {
                // Written to the keyboard that has gone.
                self.set_view_only_flag(false, cx);
            }
            self.close_screen();
            self.keyboard = keyboard;
            self.view = TypingView::Editor;
            self.waiting = None;
            self.store = false;
            self.restored = false;
            self.changed(cx);
        }
        if self.keyboard.is_none() {
            return;
        }
        if !self.restored {
            self.restore(&snapshot, cx);
        }
        if unlocked(&snapshot) {
            if self.waiting.take().is_some() {
                self.waited = true;
                self.entered(cx);
                self.changed(cx);
            }
        } else if self.view != TypingView::Editor
            && self.waiting.is_none()
            && self.panes > 0
            && snapshot.keyboard.as_ref().is_some_and(|k| k.unlock_status_known())
        {
            // A lock ends the view; the stored one stays.
            self.leave(cx);
        }
        self.changed(cx);
    }

    /// Restores the stored view once the keyboard's settings are read. While
    /// the unlock status of a locked keyboard is unknown nothing is asked
    /// for, and it is tried again.
    fn restore(&mut self, snapshot: &Snapshot, cx: &mut Context<Self>) {
        let Some(keyboard) = &snapshot.keyboard else { return };
        let Some(settings) = snapshot.settings.as_ref().filter(|s| s.uid == keyboard.uid()) else { return };
        let view = match settings.prefs.view_mode {
            "typingTest" => TypingView::Test,
            "typingView" => TypingView::ViewOnly,
            _ => TypingView::Editor,
        };
        if view != TypingView::Editor && !keyboard.unlocked() && !keyboard.unlock_status_known() {
            return;
        }
        self.restored = true;
        // Under the Analyze page the stored view is left as it is.
        if analyze_model(cx).read(cx).origin().is_some() {
            return;
        }
        if view != TypingView::Editor && self.view == TypingView::Editor && has_matrix(snapshot) {
            // Only the flag may differ from the view: a lock left it so.
            if view == TypingView::Test && settings.prefs.typing_test_view_only {
                self.set_view_only_flag(false, cx);
            }
            self.enter(view, Waiting::Restoring, cx);
        }
    }

    /// Tells the views, and the zoom, which follows the view on screen: the
    /// keyboard's own only in the editor. A stored view waiting for its
    /// unlock counts as shown already, so that the zoom does not change
    /// twice.
    fn changed(&mut self, cx: &mut Context<Self>) {
        let shown = self.shown(cx);
        let restoring = self.waiting == Some(Waiting::Restoring);
        let editor = shown == TypingView::Editor && !restoring;
        self.appearance.update(cx, |appearance, cx| appearance.set_editor_on_screen(editor, cx));
        let told = (shown, self.waiting.is_some());
        if std::mem::replace(&mut self.told, told) != told {
            cx.notify();
        }
    }
}
