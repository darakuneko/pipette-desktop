// SPDX-License-Identifier: GPL-2.0-or-later
//! The typing test screen in the window: made for the view the user is in
//! ([`TypingModel`]), and told what changes outside it, the keyboard's
//! settings, what the app config says of recording, and the keys and layers
//! of the keyboard it draws.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, SharedString, Styled as _,
    Subscription, Task, Window, div,
};
use pipette_js_json::Value;
use pipette_layout::MatrixPos;
use pipette_session::{Keyboard, KeyboardSettings, Snapshot};
use pipette_typing_test::host::HostOptions;
use pipette_typing_test::words::library::TextLibrary;

use super::keymap::watched_layer;
use crate::keyboard::{KeyboardProps, Slot};
use crate::state::window_controls::{
    always_on_top_supported, content_size, enter_compact_mode, fitted_size, leave_compact_mode,
    set_always_on_top, set_aspect_ratio, set_opacity,
};
use crate::state::{
    AnalyzeOrigin, CONSENT_KEY, SyncApplied, TypingModel, TypingView, analyze_model, app_state, typing_model,
    typing_ports,
};
use crate::typing_test::{TypingPrefs, TypingScreen, TypingScreenEvent, TypingSetup};

/// How long the window's size has to stay before it is saved.
const SAVE_SIZE_AFTER: Duration = Duration::from_millis(500);
/// The share of the screen's work area the typing view takes at most.
const MAX_SCREEN_SHARE: f64 = 0.8;

/// The window while it shows the typing view, with what it was given.
struct ViewWindow {
    ratio: f64,
    on_top: bool,
    opacity: f64,
    /// Saves the size once the resizes have stopped.
    save: Option<Task<()>>,
}

/// What the drawing under the screen was made from.
struct Drawn {
    keyboard: Arc<Keyboard>,
    layer: u8,
    layout: String,
    names: Vec<String>,
    labels: u64,
    scale: f64,
    view_only: bool,
    props: KeyboardProps,
    label: SharedString,
    pressed: Arc<HashSet<Slot>>,
}

struct Open {
    /// The connection and view the screen is for.
    key: (u64, TypingView),
    uid: String,
    screen: Entity<TypingScreen>,
    /// The settings last given to the screen: reading them again is only
    /// needed when they changed.
    settings: Arc<KeyboardSettings>,
    host: HostOptions,
    heatmap_window: u32,
    drawn: Option<Drawn>,
    _events: [Subscription; 2],
}

pub(super) struct TypingPane {
    model: Entity<TypingModel>,
    open: Option<Open>,
    /// `Some` while the window is in its compact mode.
    view_window: Option<ViewWindow>,
    _subscriptions: Vec<Subscription>,
}

/// The name of each layer, its number where it has none, as the settings
/// panel lists them.
fn layer_choices(keyboard: &Keyboard, names: &[String]) -> Vec<SharedString> {
    let count = usize::try_from(keyboard.layers()).unwrap_or(0);
    let name = |layer: usize| match names.get(layer).filter(|name| !name.is_empty()) {
        Some(name) => name.clone().into(),
        None => layer.to_string().into(),
    };
    (0..count).map(name).collect()
}

impl TypingPane {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model = typing_model(cx);
        let state = app_state(cx);
        let (session, config, labels, editor) =
            (state.session.clone(), state.config.clone(), state.labels.clone(), state.editor.clone());
        let subscriptions = vec![
            cx.observe_in(&model, window, |this, _, window, cx| this.follow(window, cx)),
            cx.observe_in(&session, window, |this, _, window, cx| this.follow(window, cx)),
            cx.observe_in(&config, window, |this, _, window, cx| this.follow(window, cx)),
            cx.observe_in(&labels, window, |this, _, window, cx| this.follow(window, cx)),
            cx.observe_in(&editor, window, |this, _, window, cx| this.follow(window, cx)),
            cx.subscribe(&model, |this, _, event: &SyncApplied, cx| this.sync_applied(&event.0, cx)),
            cx.observe_window_bounds(window, |this, window, cx| this.view_resized(window, cx)),
            cx.on_release(|this, cx| {
                this.model.update(cx, |model, cx| model.pane_closed(cx));
            }),
        ];
        model.update(cx, |model, cx| model.pane_opened(cx));
        let mut pane = Self { model, open: None, view_window: None, _subscriptions: subscriptions };
        pane.follow(window, cx);
        pane
    }

    /// A sync merge may have changed the imported texts or the run logs.
    fn sync_applied(&mut self, unit: &str, cx: &mut Context<Self>) {
        let Some(open) = &self.open else { return };
        let screen = open.screen.clone();
        if unit == pipette_keyboard_stores::TYPING_TEXT_SYNC_UNIT {
            let services = app_state(cx).backend().services.clone();
            let metas = services.typing_texts.list(&services.stores, false);
            let metas = metas.ok().map(|list| list.into_iter().map(Value::from).collect::<Vec<_>>());
            screen.update(cx, |screen, cx| screen.texts_changed(metas.as_deref(), cx));
        } else if unit == pipette_keyboard_stores::run_logs_sync_unit(&open.uid) {
            screen.update(cx, |screen, cx| screen.reload_run_logs(cx));
        }
    }

    /// The screen, while the view is one of the typing views.
    pub(super) fn screen(&self) -> Option<&Entity<TypingScreen>> {
        self.open.as_ref().map(|open| &open.screen)
    }

    fn host_options(view: TypingView, save_unnamed: bool, recording: bool, consent: bool) -> HostOptions {
        HostOptions {
            typing_test_mode: true,
            view_only: view == TypingView::ViewOnly,
            recording_active: recording,
            consent_accepted: consent,
            save_unnamed,
            option_types_characters: cfg!(target_os = "macos"),
        }
    }

    /// Makes the screen of `view`, with the keyboard's settings read.
    fn open_screen(
        &mut self,
        view: TypingView,
        snapshot: &Snapshot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(keyboard), Some(settings)) = (&snapshot.keyboard, &snapshot.settings) else { return };
        if settings.uid != keyboard.uid() {
            return;
        }
        // Ended first, so that it cannot take the session out of the new
        // screen's mode.
        self.model.update(cx, |model, _| model.close_screen());
        let prefs = TypingPrefs::read(&settings.prefs);
        let consent = app_state(cx).config.read(cx).flag(CONSENT_KEY);
        let recording = settings.prefs.typing_record_enabled;
        let host = Self::host_options(view, prefs.save_unnamed, recording, consent);
        let names: Vec<String> =
            settings.prefs.layer_names.iter().map(|n| n.to_string_lossy().into_owned()).collect();
        let device_name = snapshot.connection.device().map(|d| d.info.product_name.clone());
        let setup = TypingSetup {
            uid: keyboard.uid(),
            device_name: device_name.unwrap_or_default(),
            prefs,
            host,
            layers: layer_choices(keyboard, &names),
            library: TextLibrary::new(),
            run_logs: Default::default(),
        };
        let ports = typing_ports(cx);
        let screen = cx.new(|cx| TypingScreen::new(setup, ports, window, cx));
        let closer = screen.read(cx).closer();
        let waited = self.model.read(cx).waited();
        self.model.update(cx, |model, _| model.screen_opened(closer));
        if view == TypingView::Test {
            screen.update(cx, |screen, cx| screen.begin(waited, cx));
        }
        screen.update(cx, |screen, cx| screen.set_analyze_available(true, cx));
        // The status bar's Analyze takes no click while a test runs.
        let running = cx.observe(&screen, |this, screen, cx| {
            let running = screen.read(cx).running();
            this.model.update(cx, |model, cx| model.set_running(running, cx));
        });
        let events = cx.subscribe_in(&screen, window, |this, _, event: &TypingScreenEvent, window, cx| {
            this.asked(*event, window, cx);
        });
        // The run the Analyze page asked to see.
        if view == TypingView::Test
            && let Some(run_id) = analyze_model(cx).update(cx, |analyze, _| analyze.take_timeline())
        {
            screen.update(cx, |screen, cx| screen.show_run_timeline(&run_id, cx));
        }
        let key = (snapshot.generation, view);
        let settings = Arc::clone(settings);
        let uid = keyboard.uid();
        self.open = Some(Open {
            key,
            uid,
            screen,
            settings,
            host,
            heatmap_window: 0,
            drawn: None,
            _events: [events, running],
        });
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = self.model.read(cx).shown(cx);
        let state = app_state(cx);
        let snapshot = state.session.read(cx).handle().snapshot();
        if view == TypingView::Editor {
            if self.open.take().is_some() {
                cx.notify();
            }
            self.sync_view_window(window, cx);
            return;
        }
        if self.open.as_ref().is_none_or(|open| open.key != (snapshot.generation, view)) {
            self.open = None;
            self.open_screen(view, &snapshot, window, cx);
            cx.notify();
        }
        self.tell(&snapshot, window, cx);
        self.sync_view_window(window, cx);
    }

    fn asked(&mut self, event: TypingScreenEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            TypingScreenEvent::ExitViewOnly => self.model.update(cx, |model, cx| model.exit_view(cx)),
            TypingScreenEvent::ViewAnalytics => {
                analyze_model(cx).update(cx, |analyze, cx| analyze.open(AnalyzeOrigin::TypingView, cx));
            }
            TypingScreenEvent::ResetViewSize => {
                if let Some(size) = self.default_view_size(window, cx) {
                    enter_compact_mode(window, cx, Some(size));
                    self.save_view_size(size, cx);
                }
            }
            TypingScreenEvent::FitViewSize => {
                if let Some(size) = self.default_view_size(window, cx) {
                    let size = fitted_size(window, size);
                    enter_compact_mode(window, cx, Some(size));
                    self.save_view_size(size, cx);
                }
            }
            TypingScreenEvent::KeepViewOnTop(on) => {
                self.save_view_setting("typingTestViewOnlyAlwaysOnTop", Value::Bool(on), cx);
            }
            TypingScreenEvent::ViewOpacity(percent) => {
                let opacity = Value::Number(f64::from(percent) / 100.);
                self.save_view_setting("typingTestViewOnlyOpacity", opacity, cx);
            }
        }
    }

    fn save_view_setting(&self, key: &str, value: Value, cx: &mut Context<Self>) {
        self.model.read(cx).save_view_setting(key, value, cx);
    }

    fn save_view_size(&self, (width, height): (f64, f64), cx: &mut Context<Self>) {
        let mut size = pipette_js_json::Object::new();
        size.insert("width", Value::Number(width.round()));
        size.insert("height", Value::Number(height.round()));
        self.save_view_setting("typingTestViewOnlyWindowSize", Value::Object(size), cx);
    }

    /// The keyboard as designed, with the margins around it, made smaller
    /// where the screen is too small for it.
    fn default_view_size(&self, window: &Window, cx: &mut Context<Self>) -> Option<(f64, f64)> {
        let screen = self.open.as_ref()?.screen.read(cx);
        let (width, height) = screen.view_only_size(false, window, cx)?;
        let Some(display) = window.display(cx) else { return Some((width, height)) };
        let area = display.visible_bounds().size;
        let across = f64::from(area.width.as_f32()) * MAX_SCREEN_SHARE / width;
        let down = f64::from(area.height.as_f32()) * MAX_SCREEN_SHARE / height;
        let share = across.min(down).min(1.);
        Some(if share < 1. { ((width * share).round(), (height * share).round()) } else { (width, height) })
    }

    /// Puts the window into the shape of the view on screen: compact at the
    /// stored size, held to the drawing's ratio, on top and as opaque as the
    /// settings say in the typing view, and as it was otherwise, also when
    /// the view ended by a lock or a lost keyboard.
    fn sync_view_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.open.as_ref().filter(|open| open.key.1 == TypingView::ViewOnly);
        let Some(open) = open.filter(|open| open.drawn.is_some()) else {
            if self.view_window.take().is_some() {
                set_aspect_ratio(window, cx, 0.);
                set_always_on_top(window, cx, false);
                set_opacity(window, 1.);
                leave_compact_mode(window, cx).detach();
            }
            return;
        };
        let (screen, settings) = (open.screen.clone(), Arc::clone(&open.settings));
        let prefs = &settings.prefs;
        if self.view_window.is_none() {
            let size = prefs.typing_test_view_only_window_size.or_else(|| {
                let size = self.default_view_size(window, cx)?;
                self.save_view_size(size, cx);
                Some(size)
            });
            enter_compact_mode(window, cx, size);
            self.view_window = Some(ViewWindow { ratio: 0., on_top: false, opacity: 1., save: None });
        }
        let on_top = prefs.typing_test_view_only_always_on_top;
        let opacity = prefs.typing_test_view_only_opacity;
        let percent = (opacity * 100.).round().clamp(0., 100.) as u8;
        screen.update(cx, |screen, cx| screen.set_view_window(on_top, percent, cx));
        let drawing = screen.read(cx).view_only_size(true, window, cx);
        let Some(given) = &mut self.view_window else { return };
        if let Some((width, height)) = drawing
            && height > 0.
            && (width / height - given.ratio).abs() > 0.001
        {
            given.ratio = width / height;
            set_aspect_ratio(window, cx, given.ratio);
        }
        let on_top = on_top && always_on_top_supported();
        if given.on_top != on_top {
            given.on_top = on_top;
            set_always_on_top(window, cx, on_top);
        }
        if given.opacity != opacity {
            given.opacity = opacity;
            set_opacity(window, opacity);
        }
    }

    fn view_resized(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(given) = &mut self.view_window else { return };
        given.save = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(SAVE_SIZE_AFTER).await;
            // The window or the view may be gone.
            let _ = this.update_in(cx, |this, window, cx| {
                this.save_view_size(content_size(window), cx);
            });
        }));
    }

    /// Gives the screen what changed outside it.
    fn tell(&mut self, snapshot: &Snapshot, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &mut self.open else { return };
        let (Some(keyboard), Some(settings)) = (&snapshot.keyboard, &snapshot.settings) else { return };
        if settings.uid != keyboard.uid() || open.key.0 != snapshot.generation {
            return;
        }
        let state = app_state(cx);
        let (config, labels, editor) = (state.config.clone(), state.labels.clone(), state.editor.clone());
        let changed = (!Arc::ptr_eq(&open.settings, settings)).then(|| TypingPrefs::read(&settings.prefs));
        open.settings = Arc::clone(settings);
        let consent = config.read(cx).flag(CONSENT_KEY);
        let recording = settings.prefs.typing_record_enabled;
        let save_unnamed = settings.prefs.typing_test_save_unnamed;
        let host = Self::host_options(open.key.1, save_unnamed, recording, consent);
        let heatmap_window = match config.read(cx).value("typingHeatmapWindowMin") {
            Some(Value::Number(minutes)) if *minutes >= 1. => *minutes as u32,
            _ => 5,
        };
        let names: Vec<String> =
            settings.prefs.layer_names.iter().map(|n| n.to_string_lossy().into_owned()).collect();
        let layers = layer_choices(keyboard, &names);

        // The keymap, drawn again only when something it shows changed.
        let view_only = open.key.1 == TypingView::ViewOnly;
        let last_layer = keyboard.layers().saturating_sub(1);
        let layer = u8::try_from(snapshot.recording.active_layer.min(last_layer)).unwrap_or(0);
        let layout = settings.prefs.keyboard_layout.to_string_lossy().into_owned();
        let pack = labels.update(cx, |labels, _| labels.pack(&layout));
        let revision = labels.read(cx).revision();
        // The typing view fits the keyboard to the window itself.
        let scale = if view_only { 1. } else { editor.read(cx).keymap_scale(cx) };
        let pressed: HashSet<Slot> =
            snapshot.matrix.pressed.iter().map(|&(row, col)| Slot::Key(MatrixPos::new(row, col))).collect();
        let same = open.drawn.as_ref().is_some_and(|drawn| {
            Arc::ptr_eq(&drawn.keyboard, keyboard)
                && (drawn.layer, &drawn.layout, &drawn.names) == (layer, &layout, &names)
                && (drawn.labels, drawn.scale, drawn.view_only) == (revision, scale, view_only)
        });
        let moved = !same || open.drawn.as_ref().is_some_and(|drawn| *drawn.pressed != pressed);
        if moved {
            let pressed = Arc::new(pressed);
            let mut drawn = match open.drawn.take().filter(|_| same) {
                Some(drawn) => drawn,
                None => {
                    let (props, label) = watched_layer(keyboard, layer, &names, pack.as_deref(), scale, cx);
                    Drawn {
                        keyboard: Arc::clone(keyboard),
                        layer,
                        layout,
                        names,
                        labels: revision,
                        scale,
                        view_only,
                        props,
                        label,
                        pressed: Arc::default(),
                    }
                }
            };
            drawn.pressed = pressed;
            let mut props = drawn.props.clone();
            props.marks.pressed = Arc::clone(&drawn.pressed);
            let label = drawn.label.clone();
            open.screen.update(cx, |screen, cx| {
                screen.set_board(Some((props, label, u32::from(drawn.layer))), window, cx);
            });
            open.drawn = Some(drawn);
        }
        let options_changed = open.host != host;
        open.host = host;
        let window_changed = open.heatmap_window != heatmap_window;
        open.heatmap_window = heatmap_window;
        open.screen.update(cx, |screen, cx| {
            if let Some(prefs) = changed {
                screen.set_prefs(prefs, cx);
            }
            if options_changed {
                screen.set_host_options(host, cx);
            }
            if window_changed {
                screen.set_heatmap_window(heatmap_window, cx);
            }
            screen.set_layers(layers, cx);
        });
    }
}

impl Render for TypingPane {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().children(self.screen().cloned())
    }
}
