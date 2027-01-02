// SPDX-License-Identifier: GPL-2.0-or-later
//! The screen's state: the host it drives, its timers and what it follows of
//! it. [`actions`](super::actions) holds what the user can do,
//! [`render`](super::view) draws it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui_kit::component::input::InputState;
use gpui_kit::{
    AppContext as _, Bounds, Context, Entity, EventEmitter, FocusHandle, Pixels, ScrollHandle, SharedString,
    Subscription, Task, Window,
};
use pipette_js_json::{Object, Value};
use pipette_session::{SessionHandle, Snapshot, TypingMode, TypingRun};
use pipette_typing_test::config::{DEFAULT_DISPLAY_LINES, DEFAULT_FONT_SIZE, Mode, TypingTestConfig};
use pipette_typing_test::host::{Event, HostOptions, HostSetup, Outcome, TypingTestHost};
use pipette_typing_test::memory::TypingTestMemory;
use pipette_typing_test::results::TypingTestResult;
use pipette_typing_test::run_state::RunStatus;
use pipette_typing_test::typing_test::{COUNTDOWN_MS, Load, PendingRun, Resource};
use pipette_typing_test::weak_spot::profile::RunLogs;
use pipette_typing_test::words::library::TextLibrary;
use tokio::sync::mpsc::unbounded_channel;

use super::closer::TypingCloser;
use super::comparison::ComparisonDialog;
use super::composition::Composition;
use super::config_ops::Toggles;
use super::dead_keys::{self, DeadKeys, Waiting};
use super::heat::Heat;
use super::history::HistoryDialog;
use super::keys::HeldKeys;
use super::language::LanguageDialog;
use super::panel::SettingsPanel;
use super::ports::{Followed, Keeper, SharedHost, TypingPorts, lock, now};
use super::services::{MONKEYTYPE, TATOEBA, TypingServices};
use super::settings::{TypingPrefs, TypingSettings, field};
use super::stats::Compared;
use super::timeline::TimelinePanel;
use super::view_only::ViewMenu;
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
    /// The keyboard's settings of the typing test.
    pub prefs: TypingPrefs,
    /// The switches the settings do not hold: recording, consent and the view
    /// only mode.
    pub host: HostOptions,
    /// The names of the keyboard's layers, empty ones numbered.
    pub layers: Vec<SharedString>,
    /// The word sources loaded already.
    pub library: TextLibrary,
    pub run_logs: RunLogs,
}

/// The dialog open over the screen.
pub(super) enum Dialog {
    Name { input: Entity<InputState>, _enter: Subscription },
    Resume,
    Language(Entity<LanguageDialog>),
    Romaji(ScrollHandle),
    WeakSpot(ScrollHandle),
    Comparison(Entity<ComparisonDialog>),
    History(Entity<HistoryDialog>),
}

/// What the screen asks of the application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypingScreenEvent {
    /// Open the analysis of the keyboard's typing.
    ViewAnalytics,
    /// Leave the view only mode.
    ExitViewOnly,
    /// Give the window the default size of the view only mode.
    ResetViewSize,
    /// Give it that size's shape at its width now.
    FitViewSize,
    /// Keep the window above the others in the view only mode, or not.
    KeepViewOnTop(bool),
    /// How opaque the window is in the view only mode, in percent.
    ViewOpacity(u8),
}

/// The typing test of one keyboard: the settings panel, reading window,
/// guides, figures, keymap and controls.
pub struct TypingScreen {
    pub(super) host: SharedHost,
    pub(super) keeper: Arc<Keeper>,
    pub(super) clock: Arc<dyn pipette_session::Clock>,
    pub(super) closer: TypingCloser,
    /// The stored settings as last given, to tell what changed elsewhere.
    pub(super) stored: TypingPrefs,
    /// The run logs read for weak spot training.
    pub(super) run_logs: RunLogs,
    /// The layer the keyboard is drawn with.
    pub(super) board_layer: u32,
    /// Whether the analysis view can be asked for.
    pub(super) analyze_available: bool,
    /// The keys are still to be taken: the screen is new, or a modal over it
    /// has not closed yet.
    takes_keys: bool,
    settings: Arc<dyn TypingSettings>,
    pub(super) services: Arc<dyn TypingServices>,
    pub(super) focus: FocusHandle,
    pub(super) options: TypingOptions,
    pub(super) device_name: String,
    pub(super) memory: Option<TypingTestMemory>,
    pub(super) monkeytype_config: Option<TypingTestConfig>,
    /// The saved results of this keyboard, newest first.
    pub(super) history: Vec<TypingTestResult>,
    /// The comparison baseline of each condition.
    pub(super) baselines: Object,
    /// Every keyboard's results, for a pinned baseline.
    pub(super) pool: Rc<Vec<TypingTestResult>>,
    pub(super) compared: Option<Compared>,
    /// Goes up with every change of the history or the pool.
    pub(super) results_version: u64,
    pub(super) layers: Vec<SharedString>,
    pub(super) panel_open: bool,
    pub(super) panel: Entity<SettingsPanel>,
    pub(super) toggles: Toggles,
    /// The chosen language is still to be stored: its word list is loading.
    pub(super) save_language: bool,
    /// The name given to the finished result, and the run it is of.
    pub(super) name: (String, String),
    pub(super) dialog: Option<Dialog>,
    pub(super) held: HeldKeys,
    pub(super) dead_keys: DeadKeys,
    /// The dead key waiting for the key after it.
    pub(super) waiting: Option<Waiting>,
    pub(super) repeated: bool,
    pub(super) composition: Composition,
    pub(super) layout: Rc<RefCell<LayoutCache>>,
    /// The width the test's column had when it was last laid out.
    pub(super) pane_width: Rc<Cell<Option<Pixels>>>,
    pub(super) board: Entity<KeyboardView>,
    /// The keymap drawing as the application gave it, `None` without one.
    pub(super) board_props: Option<KeyboardProps>,
    pub(super) layer_label: SharedString,
    /// The finished run's timeline.
    pub(super) finished_timeline: Option<Entity<TimelinePanel>>,
    /// The view only mode: its menu, the pointer over it, the space the
    /// keyboard has and the presses it is coloured by.
    pub(super) menu_open: bool,
    pub(super) pointer_over: bool,
    pub(super) board_room: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// What its menu shows of the window.
    pub(super) view_window: ViewMenu,
    pub(super) heat: Heat,
    pub(super) caret_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// Whether the caret is in its visible half while it blinks.
    pub(super) blink_on: bool,
    ticker: Option<Task<()>>,
    countdown: Option<Task<()>>,
    blink: Option<Task<()>>,
    _bridge: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<TypingScreenEvent> for TypingScreen {}

impl TypingScreen {
    pub fn new(setup: TypingSetup, ports: TypingPorts, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let TypingSetup { uid, device_name, prefs, host: switches, layers, library, run_logs } = setup;
        let TypingPorts { store, settings, services, recorder, clock, entropy, session } = ports;
        let options = prefs.options(TypingOptions { host: switches, ..TypingOptions::default() });
        // Kana input judges the position of a key, which GPUI leaves out.
        #[cfg(target_os = "windows")]
        if let Err(err) = pipette_native::watch_keys() {
            log::warn!("the positions of the keys will not be told: {err}");
        }
        let host = TypingTestHost::new(
            HostSetup {
                config: prefs.config.clone(),
                language: prefs.language.clone(),
                library,
                entropy,
                history: Some(prefs.history.clone()),
                run_logs: run_logs.clone(),
            },
            now(clock.as_ref()),
        );
        let host = Arc::new(Mutex::new(host));
        let keeper = Arc::new(Keeper { uid, store, recorder });
        let closer = TypingCloser::new(Arc::clone(&host), Arc::clone(&keeper), Arc::clone(&clock), session);
        let view_only = options.host.view_only;
        let bridge = closer
            .session
            .as_ref()
            .and_then(|(session, snapshot)| Self::join(session, snapshot, &host, &keeper, view_only, cx));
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
        let mut toggles = Toggles::default();
        toggles.remember(&prefs.config);
        let model = super::actions::initial_model(&prefs, &options, &layers);
        let weak = cx.weak_entity();
        let panel = cx.new(|_| SettingsPanel::new(weak, model));
        let stored = prefs.clone();
        let mut this = Self {
            host,
            keeper,
            clock,
            closer,
            stored,
            run_logs,
            board_layer: 0,
            analyze_available: false,
            takes_keys: true,
            settings,
            services,
            focus,
            options,
            device_name,
            memory: prefs.memory,
            monkeytype_config: prefs.monkeytype_config,
            history: prefs.history,
            baselines: prefs.baselines,
            pool: Rc::default(),
            compared: None,
            results_version: 0,
            layers,
            panel_open: prefs.panel_open,
            panel,
            toggles,
            save_language: false,
            name: (String::new(), String::new()),
            dialog: None,
            held: HeldKeys::default(),
            dead_keys: dead_keys::platform(),
            waiting: None,
            repeated: false,
            composition: Composition::default(),
            layout: Rc::default(),
            pane_width: Rc::default(),
            board,
            board_props: None,
            finished_timeline: None,
            menu_open: false,
            pointer_over: false,
            board_room: Rc::default(),
            view_window: ViewMenu::default(),
            heat: Heat::default(),
            layer_label: SharedString::default(),
            caret_bounds: Rc::default(),
            blink_on: true,
            ticker: None,
            countdown: None,
            blink: None,
            _bridge: bridge,
            _subscriptions: subscriptions,
        };
        super::bind_keys(cx);
        this.send(Event::Options(this.options.host), cx);
        this.send(Event::Focus(window.is_window_active()), cx);
        this.refresh_panel(cx);
        this.read_pool(cx);
        this.read_run_logs(cx);
        window.focus(&this.focus, cx);
        this
    }

    /// Puts the session into the typing test mode and gives it the host, for
    /// the matrix frames. What the session's calls ask to keep is kept on its
    /// thread; the rest comes back to the view. The view only mode has no run:
    /// the session records its frames itself.
    fn join(
        session: &SessionHandle,
        snapshot: &Snapshot,
        host: &SharedHost,
        keeper: &Arc<Keeper>,
        view_only: bool,
        cx: &mut Context<Self>,
    ) -> Option<Task<()>> {
        let commands = session.on(snapshot);
        commands.set_base_layer(0);
        if view_only {
            commands.set_typing_mode(Some(TypingMode::View));
            return None;
        }
        let (sender, mut receiver) = unbounded_channel::<Followed>();
        let kept = Arc::clone(keeper);
        let on_outcome = Arc::new(move |outcome: Outcome| {
            kept.keep(&outcome);
            // The view may be gone; what had to be kept has been.
            let _ = sender.send(Followed::of(outcome));
        });
        commands.set_typing_mode(Some(TypingMode::Test));
        commands.set_typing_run(Some(TypingRun { host: Arc::clone(host), on_outcome }));
        Some(cx.spawn(async move |this, cx| {
            while let Some(followed) = receiver.recv().await {
                if this.update(cx, |this, cx| this.after(followed, cx)).is_err() {
                    break;
                }
            }
        }))
    }

    /// Ends the screen's part ([`TypingCloser::close`]).
    pub(super) fn close(&mut self) {
        self.heat.stop();
        self.closer.close();
    }

    /// The same end, for an owner that may outlive the view.
    pub fn closer(&self) -> TypingCloser {
        self.closer.clone()
    }

    /// Writes fields of the keyboard's settings.
    pub(super) fn write(&self, fields: Object) {
        self.settings.patch(&self.keeper.uid, fields);
    }

    /// Gives the host one event and follows what it asks.
    pub(super) fn send(&mut self, event: Event<'_>, cx: &mut Context<Self>) {
        let now = now(self.clock.as_ref());
        let followed = self.keeper.run(&self.host, event, now);
        self.after(followed, cx);
    }

    pub(super) fn after(&mut self, followed: Followed, cx: &mut Context<Self>) {
        let Followed { load, saved, renamed } = followed;
        if saved.is_some() || renamed.is_some() {
            self.follow_history(saved, renamed, cx);
        }
        match load {
            Load::Needs(pending) => self.read_resource(pending, cx),
            // The paused test's text is gone: start over.
            Load::Failed => {
                self.drop_memory();
                self.send(Event::Restart { countdown: false }, cx);
                return;
            }
            Load::Done | Load::Superseded => {}
        }
        if self.save_language {
            let language = {
                let host = lock(&self.host);
                (!host.is_language_loading()).then(|| host.language().to_owned())
            };
            if let Some(language) = language {
                self.save_language = false;
                self.write(field("typingTestLanguage", language.as_str()));
            }
        }
        self.sync_timers(cx);
        self.follow_panel(cx);
        self.follow_timeline(cx);
        self.sync_heat(cx);
        cx.notify();
    }

    /// Keeps the timeline of the finished run shown, once its log is there.
    fn follow_timeline(&mut self, cx: &mut Context<Self>) {
        let shown = self.finished_timeline.as_ref().map(|panel| panel.read(cx).run_id().to_owned());
        let (run_id, log, result) = {
            let host = lock(&self.host);
            let state = host.state();
            let finished = state.status == RunStatus::Finished;
            let log = host.last_finished_log().filter(|log| finished && log.run_id == state.run_id);
            let run_id = log.map(|log| log.run_id.clone());
            let log = log.filter(|log| shown.as_ref() != Some(&log.run_id)).cloned();
            (run_id, log, host.finished_result().cloned())
        };
        match (run_id, log) {
            (None, _) => self.finished_timeline = None,
            (Some(_), Some(log)) => {
                self.finished_timeline = Some(cx.new(|cx| TimelinePanel::new(Rc::new(log), result, cx)));
            }
            (Some(_), None) => {
                if let Some(panel) = &self.finished_timeline {
                    panel.update(cx, |panel, cx| panel.set_result(result, cx));
                }
            }
        }
    }

    /// Reads what a run needs from the services and goes on with it.
    fn read_resource(&mut self, pending: Box<PendingRun>, cx: &mut Context<Self>) {
        let answer = match &pending.resource {
            Resource::Language(name) => self.services.pack(MONKEYTYPE, name.clone()),
            Resource::TatoebaPack(language) => self.services.pack(TATOEBA, language.clone()),
            Resource::FileImport(id) => self.services.text(id.clone()),
        };
        cx.spawn(async move |this, cx| {
            let read = answer.await;
            // Gone with the screen.
            let _ = this.update(cx, |this, cx| this.supply(pending, read, cx));
        })
        .detach();
    }

    fn supply(&mut self, pending: Box<PendingRun>, read: Result<Option<Value>, ()>, cx: &mut Context<Self>) {
        let event = match read {
            Ok(value) => {
                if let Some(value) = &value {
                    let mut host = lock(&self.host);
                    let library = host.library_mut();
                    match &pending.resource {
                        Resource::Language(name) => {
                            library.insert_language(name, value);
                        }
                        Resource::TatoebaPack(language) => {
                            library.insert_tatoeba_pack(language, value);
                        }
                        Resource::FileImport(id) => {
                            library.insert_file_import(pending.ticket, id, value);
                        }
                    }
                }
                Event::Loaded(pending)
            }
            Err(()) => Event::LoadFailed(pending),
        };
        self.send(event, cx);
    }

    /// Runs the clock the run needs: the countdown, then a tick each second.
    fn sync_timers(&mut self, cx: &mut Context<Self>) {
        let (status, run_id) = {
            let host = lock(&self.host);
            (host.state().status, host.state().run_id.clone())
        };
        if self.composition.sync_run(&run_id) {
            self.forget_accent();
        }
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

    pub(super) fn drop_memory(&mut self) {
        self.memory = None;
        self.keeper.store.clear_memory(&self.keeper.uid);
    }

    /// Gives the keys to the test once no modal is over it. A modal that
    /// closes hands the focus back to where it was, which may be a button
    /// beside the test, such as the one that opened the screen.
    pub(super) fn take_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if modal_open(window, cx) {
            self.takes_keys = true;
        } else if std::mem::take(&mut self.takes_keys) {
            self.keep_keys(window, cx);
        }
    }

    /// Offers the analysis view in the view only menu.
    /// Whether a test is running.
    pub fn running(&self) -> bool {
        lock(&self.host).state().status == RunStatus::Running
    }

    /// Whether a test was begun and is not finished, or its result is not
    /// saved before it is named.
    pub(crate) fn holds_run(&self) -> bool {
        let host = lock(&self.host);
        match host.state().status {
            RunStatus::Running | RunStatus::Paused => true,
            RunStatus::Finished => host.holds_result(),
            _ => false,
        }
    }

    pub fn set_analyze_available(&mut self, available: bool, cx: &mut Context<Self>) {
        self.analyze_available = available;
        cx.notify();
    }

    /// The switches the settings do not hold.
    pub fn set_host_options(&mut self, mut host: HostOptions, cx: &mut Context<Self>) {
        host.save_unnamed = self.options.host.save_unnamed;
        self.options.host = host;
        // The view only mode has no dialogs, and only it has the menu.
        if host.view_only {
            self.dialog = None;
        } else {
            self.menu_open = false;
        }
        self.send(Event::Options(host), cx);
    }

    pub fn set_run_logs(&mut self, run_logs: RunLogs, cx: &mut Context<Self>) {
        self.run_logs = run_logs.clone();
        self.send(Event::RunLogs(run_logs), cx);
    }

    pub fn set_layers(&mut self, layers: Vec<SharedString>, cx: &mut Context<Self>) {
        if self.layers != layers {
            self.layers = layers;
            self.refresh_panel(cx);
        }
    }

    /// The imported texts changed (a sync or an edit): `metas` is the store's
    /// list, `None` when it could not be read.
    pub fn texts_changed(&mut self, metas: Option<&[Value]>, cx: &mut Context<Self>) {
        lock(&self.host).library_mut().revalidate_file_imports(metas);
        cx.notify();
    }

    /// The keymap drawing under the test, the name of its layer and the
    /// layer, `None` without one.
    pub fn set_board(
        &mut self,
        props: Option<(KeyboardProps, SharedString, u32)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut changed = self.board_props.is_some() != props.is_some();
        match props {
            Some((props, label, layer)) => {
                self.board_layer = layer;
                changed |= self.layer_label != label;
                self.layer_label = label;
                // The drawing draws itself again when it changes.
                self.board.update(cx, |board, cx| board.set_props(props.clone(), window, cx));
                self.board_props = Some(props);
                self.mark_board(cx);
                self.sync_heat(cx);
            }
            None => self.board_props = None,
        }
        if changed {
            cx.notify();
        }
    }

    /// Whether the last key taken was a repeat, for tests.
    pub fn last_key_repeated(&self) -> bool {
        self.repeated
    }

    /// How many times the panel was given something else to draw, for
    /// tests.
    pub fn panel_updates(&self, cx: &gpui_kit::App) -> usize {
        self.panel.read(cx).updates
    }

    /// The WPM the run is compared with, for tests.
    pub fn compared_wpm(&mut self) -> Option<f64> {
        let host = Arc::clone(&self.host);
        let host = lock(&host);
        self.comparison(&host).map(|stats| stats.wpm)
    }

    /// How many times the words were laid out, for tests.
    pub fn layouts_built(&self) -> usize {
        self.layout.borrow().built
    }

    /// Reads the run, for the owner and for tests.
    pub fn with_host<R>(&self, read: impl FnOnce(&TypingTestHost) -> R) -> R {
        read(&lock(&self.host))
    }
}
