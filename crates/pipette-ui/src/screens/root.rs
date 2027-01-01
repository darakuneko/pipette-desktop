// SPDX-License-Identifier: GPL-2.0-or-later
//! The window's content: the device list while nothing is open, else the
//! connected view with its banners and status bar, showing the keymap editor,
//! the typing test or the typing view; the Analyze page in place of either
//! while asked for; the connecting overlay and the unlock dialog over it.

use std::sync::Arc;

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Render, StyleRefinement, Styled as _, Subscription, Window, div,
};
use pipette_session::{ConnectStage, Connection, Mode, Snapshot};

use super::analyze::AnalyzePane;
use super::banners::banners;
use super::connecting::Connecting;
use super::device_selector::DeviceSelector;
use super::file_prompts::{error_banners, file_question};
use super::keymap::KeymapPane;
use super::lock_confirm::lock_confirm;
use super::missing_label::missing_label_dialog;
use super::quitting::quitting;
use super::status_bar::Footer;
use super::typing::TypingPane;
use super::typing_record::RecordDialog;
use super::unlock::UnlockDialog;
use super::upload_confirm::upload_confirm;
use crate::app::APP_TITLE;
use crate::components::{cached_view, modal_open};
use crate::metrics::space;
use crate::shell::WindowShell;
use crate::state::{Quitting, TypingView, app_state, bounds_changed, is_quitting, motion, typing_model};
use crate::typing_test::TypingScreen;

/// What the window shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Screen {
    Selector,
    /// The connected view, under the overlay while it is being opened.
    Connected,
}

fn screen_of(connection: &Connection) -> Screen {
    match connection {
        // Until the keyboard is open the list stays, with its buttons off.
        Connection::Disconnected | Connection::Connecting { stage: ConnectStage::Opening, .. } => {
            Screen::Selector
        }
        _ => Screen::Connected,
    }
}

pub struct RootView {
    focus: FocusHandle,
    selector: Entity<DeviceSelector>,
    keymap: Entity<KeymapPane>,
    footer: Entity<Footer>,
    typing: Entity<TypingPane>,
    record: Entity<RecordDialog>,
    analyze: Entity<AnalyzePane>,
    unlock: Entity<UnlockDialog>,
    connecting: Option<Entity<Connecting>>,
    draws: u64,
    _subscriptions: Vec<Subscription>,
}

impl RootView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let state = app_state(cx);
        let (session, editor) = (state.session.clone(), state.editor.clone());
        let layouts = state.layouts.clone();
        let (appearance, labels) = (state.appearance.clone(), state.labels.clone());
        let config = state.config.clone();
        let missing = crate::state::missing_label::model(cx);
        let upload = crate::state::hub::confirm::model(cx);
        let selector = cx.new(|cx| DeviceSelector::new(window, cx));
        let keymap = cx.new(|cx| KeymapPane::new(window, cx));
        let typing = cx.new(|cx| TypingPane::new(window, cx));
        let record = cx.new(RecordDialog::new);
        let footer = cx.new(|cx| Footer::new(record.clone(), cx));
        let unlock = cx.new(|cx| UnlockDialog::new(window, cx));
        let analyze = cx.new(|cx| AnalyzePane::new(window, cx));
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        motion::ask(cx);
        let subscriptions = vec![
            cx.observe(&analyze, |_, _, cx| cx.notify()),
            cx.observe(&session, |_, _, cx| cx.notify()),
            cx.observe(&editor, |_, _, cx| cx.notify()),
            cx.observe(&layouts, |_, _, cx| cx.notify()),
            // What their lists are told of goes with the errors.
            cx.observe(&appearance, |_, _, cx| cx.notify()),
            cx.observe(&labels, |_, _, cx| cx.notify()),
            cx.observe(&missing, |_, _, cx| cx.notify()),
            cx.observe(&config, |_, _, cx| cx.notify()),
            cx.observe(&upload, |_, _, cx| cx.notify()),
            cx.observe(&typing_model(cx), |_, _, cx| cx.notify()),
            cx.observe_global::<Quitting>(|_, cx| cx.notify()),
            cx.observe_window_bounds(window, |_, window, cx| bounds_changed(window, cx)),
            cx.observe_window_activation(window, |_, window, cx| motion::follow(window, cx)),
            // A focused field that goes away would leave the keys nowhere.
            cx.on_focus_lost(window, |this, window, cx| window.focus(&this.focus, cx)),
        ];
        Self {
            focus,
            selector,
            keymap,
            footer,
            typing,
            record,
            analyze,
            unlock,
            connecting: None,
            draws: 0,
            _subscriptions: subscriptions,
        }
    }

    /// The keymap editor's shortcuts, unless a text input or a modal has the
    /// keys.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let typing = window.context_stack().iter().any(|context| context.contains("Input"));
        if typing || modal_open(window, cx) {
            return;
        }
        let state = app_state(cx);
        let snapshot = state.session.read(cx).snapshot();
        // The shortcuts are the editor's.
        if self.analyze.read(cx).shown()
            || screen_of(&snapshot.connection) != Screen::Connected
            || typing_model(cx).read(cx).shown(cx) != TypingView::Editor
        {
            return;
        }
        let editor = state.editor.clone();
        let keystroke = &event.keystroke;
        let modifiers = keystroke.modifiers;
        let command = modifiers.control || modifiers.platform;
        let key = keystroke.key.to_ascii_lowercase();
        match key.as_str() {
            "escape" => editor.update(cx, |editor, cx| editor.deselect(cx)),
            "z" if command && !modifiers.shift => {
                cx.stop_propagation();
                editor.update(cx, |editor, cx| editor.undo(None, cx));
            }
            "z" if command => {
                cx.stop_propagation();
                editor.update(cx, |editor, cx| editor.redo(cx));
            }
            "y" if command && !modifiers.shift => {
                cx.stop_propagation();
                editor.update(cx, |editor, cx| editor.redo(cx));
            }
            _ => {}
        }
    }

    /// The keymap editor, for tests and tools.
    /// How many times the window has been drawn.
    pub fn draws(&self) -> u64 {
        self.draws
    }

    pub fn keymap(&self) -> &Entity<KeymapPane> {
        &self.keymap
    }

    fn connecting_view(&mut self, snapshot: &Snapshot, cx: &mut Context<Self>) -> Option<Entity<Connecting>> {
        let overlay = match &snapshot.connection {
            Connection::Connecting { stage, .. } => *stage != ConnectStage::Opening,
            // A cloud download for the keyboard just opened, or the keyboard
            // being read anew.
            Connection::Connected { mode: Mode::Device, .. } => {
                snapshot.syncing
                    || snapshot.reading.is_some()
                    || app_state(cx).layouts.read(cx).upgrading().is_some()
            }
            _ => false,
        };
        if !overlay {
            self.connecting = None;
        } else if self.connecting.is_none() {
            self.connecting = Some(cx.new(Connecting::new));
        }
        self.connecting.clone()
    }

    /// The typing test screen, for tests and tools.
    pub fn typing_screen(&self, cx: &App) -> Option<Entity<TypingScreen>> {
        self.typing.read(cx).screen().cloned()
    }

    fn connected(&self, snapshot: &Snapshot, view: TypingView, window: &Window, cx: &App) -> Vec<AnyElement> {
        let area = div().flex().flex_col().flex_1().min_h_0();
        if view == TypingView::ViewOnly {
            // The keyboard alone, over the whole window.
            return vec![area.child(self.typing.clone()).into_any_element()];
        }
        let shown = if view == TypingView::Test {
            area.p(space(4.)).child(self.typing.clone())
        } else {
            let keymap =
                cached_view(&self.keymap, StyleRefinement::default().flex_1().min_h_0().w_full(), window);
            area.p(space(4.)).child(keymap)
        };
        let mut children = banners(snapshot, cx);
        children.push(shown.into_any_element());
        children.extend(error_banners(cx));
        children
    }
}

impl Render for RootView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.draws += 1;
        // Nothing is left to use once the quit has started.
        if is_quitting(cx) {
            return div()
                .size_full()
                .track_focus(&self.focus)
                .child(WindowShell::new(APP_TITLE).child(quitting(cx)))
                // An update says that the app starts again.
                .children(super::update_window::restarting(window, cx));
        }
        let snapshot = Arc::clone(app_state(cx).session.read(cx).snapshot());
        let screen = screen_of(&snapshot.connection);
        let overlay = self.connecting_view(&snapshot, cx);
        let analyze = self.analyze.read(cx).shown().then(|| self.analyze.clone());
        let shell = match screen {
            // The page takes the place of the list, or of the keyboard's view
            // and its status bar, under what tells of the keyboard.
            _ if analyze.is_some() => {
                let page = analyze.map(|page| div().flex_1().min_h_0().w_full().child(page));
                let told = match screen {
                    Screen::Connected => banners(&snapshot, cx),
                    Screen::Selector => Vec::new(),
                };
                WindowShell::new(APP_TITLE).children(told).children(page).children(error_banners(cx))
            }
            // What a lost keyboard may have been left with is told here too.
            Screen::Selector => {
                WindowShell::new(APP_TITLE).child(self.selector.clone()).children(error_banners(cx))
            }
            Screen::Connected => {
                let view = typing_model(cx).read(cx).shown(cx);
                let shell = WindowShell::new(APP_TITLE);
                // The typing view has no status bar.
                let shell =
                    if view == TypingView::ViewOnly { shell } else { shell.status_bar(self.footer.clone()) };
                shell.children(self.connected(&snapshot, view, window, cx))
            }
        };
        div()
            .size_full()
            .relative()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .child(shell)
            .children(overlay)
            .child(self.record.clone())
            .child(self.unlock.clone())
            .child(super::mcp::overlay(window, cx))
            .child(super::settings_windows::overlay(window, cx))
            .child(super::pack_windows::overlay(screen == Screen::Connected, window, cx))
            .child(super::update_window::overlay(window, cx))
            .children(lock_confirm(cx))
            .children(super::ja_removed::ja_removed_notice(cx))
            .children(missing_label_dialog(&crate::state::missing_label::model(cx), cx))
            .children(file_question(cx))
            .children(upload_confirm(&crate::state::hub::confirm::model(cx), cx))
    }
}
