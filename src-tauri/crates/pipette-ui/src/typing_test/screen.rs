// SPDX-License-Identifier: GPL-2.0-or-later
//! The screen's state: the host it drives, its timers, its input and its
//! dialogs. [`render`](super::render) draws it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    App, AppContext as _, Bounds, Context, Entity, EntityInputHandler, EventEmitter, FocusHandle,
    KeyDownEvent, KeyUpEvent, Modifiers, Pixels, Point, SharedString, Subscription, Task, UTF16Selection,
    Window,
};
use pipette_js_json::Value;
use pipette_session::{SessionHandle, TypingMode, TypingRun};
use pipette_typing_test::config::{DEFAULT_DISPLAY_LINES, DEFAULT_FONT_SIZE, Mode, TypingTestConfig};
use pipette_typing_test::host::{Event, HostOptions, HostSetup, Outcome, TypingTestHost};
use pipette_typing_test::memory::TypingTestMemory;
use pipette_typing_test::results::TypingTestResult;
use pipette_typing_test::run_state::RunStatus;
use pipette_typing_test::typing_test::{COUNTDOWN_MS, Load, PendingRun};
use pipette_typing_test::weak_spot::profile::RunLogs;
use pipette_typing_test::words::library::TextLibrary;
use tokio::sync::mpsc::unbounded_channel;

use super::composition::Composition;
use super::keys::{HeldKeys, key_event};
use super::ports::{Keeper, SharedHost, TypingPorts, lock, now};
use super::words::LayoutCache;
use crate::components::modal_open;
use crate::keyboard::{KeyboardProps, KeyboardView};

/// The switches of the screen besides the test's config.
#[derive(Debug, Clone, PartialEq)]
pub struct TypingOptions {
    pub host: HostOptions,
    /// The lines of the reading window.
    pub lines: u32,
    /// In design pixels.
    pub font_size: f32,
    pub show_stats: bool,
    pub show_controls: bool,
    pub show_keymap: bool,
}

impl Default for TypingOptions {
    fn default() -> Self {
        Self {
            host: HostOptions::default(),
            lines: DEFAULT_DISPLAY_LINES as u32,
            font_size: DEFAULT_FONT_SIZE as f32,
            show_stats: true,
            show_controls: true,
            show_keymap: true,
        }
    }
}

/// What the screen starts with, as the application has it.
pub struct TypingSetup {
    /// The keyboard the results, run logs and paused test belong to.
    pub uid: String,
    /// The keyboard's name, a chip of the result name.
    pub device_name: String,
    pub config: TypingTestConfig,
    pub language: String,
    /// The word sources loaded already.
    pub library: TextLibrary,
    /// The saved results, newest first; `None` while not read.
    pub history: Option<Vec<TypingTestResult>>,
    pub run_logs: RunLogs,
    /// The keyboard's paused test.
    pub memory: Option<TypingTestMemory>,
    pub options: TypingOptions,
}

/// What the screen asks of the application.
#[derive(Debug, Clone)]
pub enum TypingEvent {
    /// Read what the run needs and give it back with
    /// [`TypingScreen::supply`].
    Load(Box<PendingRun>),
}

/// What reading a [`PendingRun`]'s resource gave.
#[derive(Debug, Clone)]
pub enum Supplied {
    /// The `lang_get` answer of a word list.
    Language(Value),
    /// The sentence pack of a language.
    TatoebaPack(Value),
    /// The `{meta, data}` record of an imported text.
    FileImport(Value),
    /// There is no such resource.
    Missing,
    /// Reading it failed.
    Failed,
}

/// The dialog open over the screen.
pub(super) enum Dialog {
    Name { input: Entity<InputState>, _enter: Subscription },
    Resume,
}

/// The typing test of one keyboard: the reading window, guides, figures,
/// keymap and controls.
pub struct TypingScreen {
    pub(super) host: SharedHost,
    pub(super) keeper: Arc<Keeper>,
    pub(super) clock: Arc<dyn pipette_session::Clock>,
    session: Option<SessionHandle>,
    pub(super) focus: FocusHandle,
    pub(super) options: TypingOptions,
    pub(super) device_name: String,
    pub(super) memory: Option<TypingTestMemory>,
    /// The name given to the finished result, and the run it is of.
    pub(super) name: (String, String),
    pub(super) dialog: Option<Dialog>,
    pub(super) held: HeldKeys,
    repeated: bool,
    pub(super) composition: Composition,
    pub(super) layout: Rc<RefCell<LayoutCache>>,
    /// The width the screen had when it was last laid out.
    pub(super) pane_width: Rc<Cell<Option<Pixels>>>,
    pub(super) board: Entity<KeyboardView>,
    pub(super) has_board: bool,
    pub(super) layer_label: SharedString,
    pub(super) caret_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// Whether the caret is in its visible half while it blinks.
    pub(super) blink_on: bool,
    ticker: Option<Task<()>>,
    countdown: Option<Task<()>>,
    blink: Option<Task<()>>,
    closed: bool,
    _bridge: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<TypingEvent> for TypingScreen {}

impl TypingScreen {
    pub fn new(setup: TypingSetup, ports: TypingPorts, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let TypingSetup { uid, device_name, config, language, library, history, run_logs, memory, options } =
            setup;
        let TypingPorts { store, recorder, clock, entropy, session } = ports;
        let host = TypingTestHost::new(
            HostSetup { config, language, library, entropy, history, run_logs },
            now(clock.as_ref()),
        );
        let host = Arc::new(Mutex::new(host));
        let keeper = Arc::new(Keeper { uid, store, recorder });
        let bridge = session.as_ref().map(|session| Self::join(session, &host, &keeper, cx));
        let board = cx.new(|cx| KeyboardView::new("typing-keyboard", KeyboardProps::default(), window, cx));
        let focus = cx.focus_handle();
        let subscriptions = vec![
            cx.observe_window_activation(window, |this, window, cx| {
                this.window_active(window.is_window_active(), cx);
            }),
            // The platform may hold the view past its window, through the
            // input handler.
            {
                let screen = cx.weak_entity();
                let own = window.window_handle().window_id();
                cx.on_window_closed(move |cx, closed| {
                    if closed == own {
                        // Gone already: its release closed it.
                        let _ = screen.update(cx, |this, _| this.close());
                    }
                })
            },
            cx.on_release(|this, _| this.close()),
            cx.on_app_quit(|this, _| {
                this.close();
                async {}
            }),
        ];
        let mut this = Self {
            host,
            keeper,
            clock,
            session,
            focus,
            options: options.clone(),
            device_name,
            memory,
            name: (String::new(), String::new()),
            dialog: None,
            held: HeldKeys::default(),
            repeated: false,
            composition: Composition::default(),
            layout: Rc::default(),
            pane_width: Rc::default(),
            board,
            has_board: false,
            layer_label: SharedString::default(),
            caret_bounds: Rc::default(),
            blink_on: true,
            ticker: None,
            countdown: None,
            blink: None,
            closed: false,
            _bridge: bridge,
            _subscriptions: subscriptions,
        };
        super::bind_keys(cx);
        this.send(Event::Options(options.host), cx);
        this.send(Event::Focus(window.is_window_active()), cx);
        window.focus(&this.focus, cx);
        this
    }

    /// Puts the session into the typing test mode and gives it the host, for
    /// the matrix frames. What the session's calls ask to keep is kept on its
    /// thread; the rest comes back to the view.
    fn join(
        session: &SessionHandle,
        host: &SharedHost,
        keeper: &Arc<Keeper>,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let (sender, mut receiver) = unbounded_channel::<Load>();
        let kept = Arc::clone(keeper);
        let on_outcome = Arc::new(move |outcome: Outcome| {
            kept.keep(&outcome);
            // The view may be gone; what had to be kept has been.
            let _ = sender.send(outcome.load);
        });
        let snapshot = session.snapshot();
        let commands = session.on(&snapshot);
        commands.set_typing_mode(Some(TypingMode::Test));
        commands.set_typing_run(Some(TypingRun { host: Arc::clone(host), on_outcome }));
        cx.spawn(async move |this, cx| {
            while let Some(load) = receiver.recv().await {
                if this.update(cx, |this, cx| this.after(load, cx)).is_err() {
                    break;
                }
            }
        })
    }

    /// Ends the screen's part: a run whose time is up is saved, and the
    /// session stops feeding the host.
    fn close(&mut self) {
        if std::mem::replace(&mut self.closed, true) {
            return;
        }
        if let Some(session) = &self.session {
            let snapshot = session.snapshot();
            let commands = session.on(&snapshot);
            commands.set_typing_run(None);
            commands.set_typing_mode(None);
        }
        let now = now(self.clock.as_ref());
        // Needs nothing from the view: a load asked for is dropped.
        let _ = self.keeper.run(&self.host, Event::Tick, now);
        let _ = self.keeper.run(&self.host, Event::Close, now);
    }

    /// Gives the host one event and follows what it asks.
    pub(super) fn send(&mut self, event: Event<'_>, cx: &mut Context<Self>) {
        let now = now(self.clock.as_ref());
        let load = self.keeper.run(&self.host, event, now);
        self.after(load, cx);
    }

    fn after(&mut self, load: Load, cx: &mut Context<Self>) {
        match load {
            Load::Needs(pending) => cx.emit(TypingEvent::Load(pending)),
            // The paused test's text is gone: start over.
            Load::Failed => {
                self.memory = None;
                self.keeper.store.clear_memory(&self.keeper.uid);
                self.send(Event::Restart { countdown: false }, cx);
                return;
            }
            Load::Done | Load::Superseded => {}
        }
        self.sync_timers(cx);
        cx.notify();
    }

    /// Runs the clock the run needs: the countdown, then a tick each second.
    fn sync_timers(&mut self, cx: &mut Context<Self>) {
        let (status, run_id) = {
            let host = lock(&self.host);
            (host.state().status, host.state().run_id.clone())
        };
        self.composition.sync_run(&run_id);
        match status {
            RunStatus::Countdown if self.countdown.is_none() => {
                self.countdown = Some(Self::after_delay(cx, COUNTDOWN_MS, false, Event::CountdownDone));
            }
            RunStatus::Countdown => {}
            _ => self.countdown = None,
        }
        match status {
            RunStatus::Running if self.ticker.is_none() => {
                self.ticker = Some(Self::after_delay(cx, 1000., true, Event::Tick));
            }
            RunStatus::Running => {}
            _ => self.ticker = None,
        }
        // The caret blinks until the first key.
        if status != RunStatus::Waiting {
            self.blink = None;
            self.blink_on = true;
        } else if self.blink.is_none() {
            self.blink = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_millis(500)).await;
                    let toggled = this.update(cx, |this, cx| {
                        this.blink_on = !this.blink_on;
                        cx.notify();
                    });
                    if toggled.is_err() {
                        break;
                    }
                }
            }));
        }
    }

    fn after_delay(cx: &mut Context<Self>, ms: f64, repeat: bool, event: Event<'static>) -> Task<()> {
        let delay = Duration::from_millis(ms as u64);
        let tick = matches!(event, Event::Tick);
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(delay).await;
                let event = if tick { Event::Tick } else { Event::CountdownDone };
                if this.update(cx, |this, cx| this.send(event, cx)).is_err() || !repeat {
                    break;
                }
            }
        })
    }

    /// Enters the test: the keyboard's paused test of the current text is
    /// shown to go on with, else a new run starts.
    pub fn begin(&mut self, countdown: bool, cx: &mut Context<Self>) {
        let paused = {
            let host = lock(&self.host);
            match (&self.memory, &host.config().mode) {
                (Some(memory), Mode::FileImport { text_id }) if memory.text_id == *text_id => {
                    Some(memory.clone())
                }
                _ => None,
            }
        };
        match paused {
            Some(memory) => self.send(Event::Restore { memory, resume: false }, cx),
            None => self.send(Event::Restart { countdown }, cx),
        }
    }

    /// Gives what a [`TypingEvent::Load`] asked for.
    pub fn supply(&mut self, pending: PendingRun, supplied: Supplied, cx: &mut Context<Self>) {
        {
            let mut host = lock(&self.host);
            let library = host.library_mut();
            match (&supplied, &pending.resource) {
                (Supplied::Language(data), pipette_typing_test::typing_test::Resource::Language(name)) => {
                    library.insert_language(name, data);
                }
                (
                    Supplied::TatoebaPack(data),
                    pipette_typing_test::typing_test::Resource::TatoebaPack(name),
                ) => {
                    library.insert_tatoeba_pack(name, data);
                }
                (
                    Supplied::FileImport(record),
                    pipette_typing_test::typing_test::Resource::FileImport(id),
                ) => {
                    library.insert_file_import(pending.ticket, id, record);
                }
                _ => {}
            }
        }
        let pending = Box::new(pending);
        let event = match supplied {
            Supplied::Failed => Event::LoadFailed(pending),
            _ => Event::Loaded(pending),
        };
        self.send(event, cx);
    }

    pub fn options(&self) -> &TypingOptions {
        &self.options
    }

    pub fn set_options(&mut self, options: TypingOptions, cx: &mut Context<Self>) {
        let host = options.host;
        self.options = options;
        self.send(Event::Options(host), cx);
    }

    pub fn set_history(&mut self, history: Option<Vec<TypingTestResult>>, cx: &mut Context<Self>) {
        self.send(Event::History(history), cx);
    }

    pub fn set_run_logs(&mut self, run_logs: RunLogs, cx: &mut Context<Self>) {
        self.send(Event::RunLogs(run_logs), cx);
    }

    /// Takes a config the user chose, or the stored one. Another imported
    /// text drops the paused test.
    pub fn set_config(&mut self, config: TypingTestConfig, cx: &mut Context<Self>) {
        if let (Some(memory), Mode::FileImport { text_id }) = (&self.memory, &config.mode)
            && memory.text_id != *text_id
        {
            self.memory = None;
            self.keeper.store.clear_memory(&self.keeper.uid);
        }
        self.send(Event::SetConfig(config), cx);
    }

    pub fn set_language(&mut self, language: &str, cx: &mut Context<Self>) {
        self.send(Event::SetLanguage(language.to_owned()), cx);
    }

    /// The keyboard's paused test, after a sync.
    pub fn set_memory(&mut self, memory: Option<TypingTestMemory>, cx: &mut Context<Self>) {
        self.memory = memory;
        cx.notify();
    }

    /// The imported texts changed (a sync or an edit): `metas` is the store's
    /// list, `None` when it could not be read.
    pub fn texts_changed(&mut self, metas: Option<&[Value]>, cx: &mut Context<Self>) {
        lock(&self.host).library_mut().revalidate_file_imports(metas);
        cx.notify();
    }

    /// The keymap drawing under the test and the name of its layer, `None`
    /// without one.
    pub fn set_board(
        &mut self,
        props: Option<(KeyboardProps, SharedString)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let was = self.has_board;
        self.has_board = props.is_some();
        let mut changed = was != self.has_board;
        if let Some((props, label)) = props {
            changed |= self.layer_label != label;
            self.layer_label = label;
            // The drawing draws itself again when it changes.
            self.board.update(cx, |board, cx| board.set_props(props, window, cx));
        }
        if changed {
            cx.notify();
        }
    }

    /// Whether the last key taken was a repeat, for tests.
    pub fn last_key_repeated(&self) -> bool {
        self.repeated
    }

    /// How many times the words were laid out, for tests.
    pub fn layouts_built(&self) -> usize {
        self.layout.borrow().built
    }

    /// Reads the run, for the owner and for tests.
    pub fn with_host<R>(&self, read: impl FnOnce(&TypingTestHost) -> R) -> R {
        read(&lock(&self.host))
    }

    // --- Controls ---

    pub(super) fn restart(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.send(Event::Restart { countdown: false }, cx);
    }

    pub(super) fn pause(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let now = now(self.clock.as_ref());
        let load = {
            let mut outcome = lock(&self.host).handle(Event::Pause, now);
            for event in std::mem::take(&mut outcome.events) {
                self.keeper.recorder.event(event);
            }
            if let Some(memory) = &outcome.save_memory {
                self.memory = Some(memory.clone());
            }
            self.keeper.keep(&outcome);
            outcome.load
        };
        self.after(load, cx);
    }

    pub(super) fn ask_resume(&mut self, cx: &mut Context<Self>) {
        self.dialog = Some(Dialog::Resume);
        cx.notify();
    }

    pub(super) fn resume(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_dialog(window, cx);
        if let Some(memory) = self.memory.clone() {
            self.send(Event::Restore { memory, resume: true }, cx);
        }
    }

    /// Drops the paused test and starts the text again.
    pub(super) fn restart_from_start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_dialog(window, cx);
        self.memory = None;
        self.keeper.store.clear_memory(&self.keeper.uid);
        self.send(Event::Restart { countdown: false }, cx);
    }

    pub(super) fn ask_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(window, cx));
        let name = self.current_name();
        input.update(cx, |input, cx| input.set_value(name, window, cx));
        let enter = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.save_name(window, cx);
            }
        });
        self.dialog = Some(Dialog::Name { input, _enter: enter });
        cx.notify();
    }

    /// The name given to the finished run shown.
    pub(super) fn current_name(&self) -> String {
        let run_id = lock(&self.host).state().run_id.clone();
        if self.name.0 == run_id { self.name.1.clone() } else { String::new() }
    }

    pub(super) fn save_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Dialog::Name { input, .. }) = &self.dialog else { return };
        let name = input.read(cx).value().trim().to_owned();
        self.close_dialog(window, cx);
        self.name = (lock(&self.host).state().run_id.clone(), name.clone());
        self.send(Event::Name(name), cx);
    }

    pub(super) fn close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dialog = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    // --- Keys ---

    fn taking_keys(&self, window: &Window, cx: &App) -> bool {
        self.dialog.is_none() && !modal_open(window, cx) && !self.options.host.view_only
    }

    pub(super) fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.taking_keys(window, cx) {
            return;
        }
        let keycode = keycode();
        if self.take_key(&event.keystroke, window.modifiers(), keycode, event.is_held, cx) {
            cx.stop_propagation();
            window.prevent_default();
        }
    }

    /// Types one key press; `keycode` is the XKB keycode where the platform
    /// gives one. Returns whether the test took it, so that nothing else
    /// does.
    pub fn take_key(
        &mut self,
        keystroke: &gpui_kit::Keystroke,
        modifiers: Modifiers,
        keycode: Option<u32>,
        is_held: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let repeat = self.held.press(keycode, is_held);
        self.repeated = repeat;
        if self.composition.is_composing() {
            // A key of a dead key or compose sequence, which types nothing
            // by itself.
            if keystroke.key_char.is_none() {
                return true;
            }
            // The key that completes the sequence, or one that went past the
            // input method.
            for event in self.composition.end("") {
                self.send(event, cx);
            }
        }
        let Some(key) = key_event(keystroke, modifiers, keycode, repeat).for_test(false) else {
            return false;
        };
        self.send(Event::Key(key), cx);
        true
    }

    pub(super) fn key_up(&mut self, _: &KeyUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.held.release(keycode());
    }

    pub(super) fn window_active(&mut self, active: bool, cx: &mut Context<Self>) {
        if !active {
            // Releases made elsewhere are not seen.
            self.held.clear();
            for event in self.composition.end("") {
                self.send(event, cx);
            }
        }
        self.send(Event::Focus(active), cx);
    }

    // --- Input method ---

    fn guide_shown(&self) -> bool {
        let mut host = lock(&self.host);
        host.romaji_guide().is_some() || host.kana_guide().is_some()
    }

    fn accepts_text(&self, window: &Window, cx: &App) -> bool {
        let status = lock(&self.host).state().status;
        matches!(status, RunStatus::Waiting | RunStatus::Running) && self.taking_keys(window, cx)
    }

    fn send_all(&mut self, events: Vec<Event<'static>>, cx: &mut Context<Self>) {
        for event in events {
            self.send(event, cx);
        }
    }
}

/// The XKB keycode of the key event being handled, where the platform tells.
fn keycode() -> Option<u32> {
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    {
        gpui_platform_linux::last_key_code()
    }
    #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
    {
        None
    }
}

impl EntityInputHandler for TypingScreen {
    fn text_for_range(
        &mut self,
        range: std::ops::Range<usize>,
        _: &mut Option<std::ops::Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let units: Vec<u16> = self.composition.marked().encode_utf16().collect();
        units.get(range.start.min(units.len())..range.end.min(units.len())).map(String::from_utf16_lossy)
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let end = self.composition.marked().encode_utf16().count();
        Some(UTF16Selection { range: end..end, reversed: false })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<std::ops::Range<usize>> {
        let end = self.composition.marked().encode_utf16().count();
        (end > 0).then_some(0..end)
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let events = self.composition.end("");
        self.send_all(events, cx);
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<std::ops::Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Typed text comes without a composition only on Linux, where keys a
        // compose sequence or an input method commits reach the field alone.
        let allowed = cfg!(any(target_os = "linux", target_os = "freebsd")) && self.taking_keys(window, cx);
        let now = self.clock.monotonic_ms() as f64;
        let events = self.composition.commit(text, allowed, now);
        self.send_all(events, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<std::ops::Range<usize>>,
        new_text: &str,
        _: Option<std::ops::Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let guide_shown = self.guide_shown();
        let events = self.composition.preedit(new_text, guide_shown);
        self.send_all(events, cx);
    }

    fn bounds_for_range(
        &mut self,
        _: std::ops::Range<usize>,
        element_bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        // Where the candidate window goes: at the caret.
        Some(self.caret_bounds.get().unwrap_or(element_bounds))
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }

    fn accepts_text_input(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.accepts_text(window, cx)
    }
}
