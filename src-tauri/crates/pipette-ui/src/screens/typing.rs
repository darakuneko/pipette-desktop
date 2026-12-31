// SPDX-License-Identifier: GPL-2.0-or-later
//! The typing test screen in the window: made for the view the user is in
//! ([`TypingModel`]), and told what changes outside it, the keyboard's
//! settings, what the app config says of recording, and the keys and layers
//! of the keyboard it draws.

use std::collections::HashSet;
use std::sync::Arc;

use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, SharedString, Styled as _,
    Subscription, Window, div,
};
use pipette_js_json::Value;
use pipette_layout::MatrixPos;
use pipette_session::{Keyboard, KeyboardSettings, Snapshot};
use pipette_typing_test::host::HostOptions;
use pipette_typing_test::words::library::TextLibrary;

use super::keymap::watched_layer;
use crate::keyboard::{KeyboardProps, Slot};
use crate::state::{
    CONSENT_KEY, SyncApplied, TypingModel, TypingView, app_state, typing_model, typing_ports,
};
use crate::typing_test::{TypingPrefs, TypingScreen, TypingScreenEvent, TypingSetup};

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
    _events: Subscription,
}

pub(super) struct TypingPane {
    model: Entity<TypingModel>,
    open: Option<Open>,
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
            cx.on_release(|this, cx| {
                this.model.update(cx, |model, cx| model.pane_closed(cx));
            }),
        ];
        model.update(cx, |model, cx| model.pane_opened(cx));
        let mut pane = Self { model, open: None, _subscriptions: subscriptions };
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
        let model = self.model.clone();
        let events = cx.subscribe(&screen, move |_, _, event: &TypingScreenEvent, cx| match event {
            TypingScreenEvent::ExitViewOnly => model.update(cx, |model, cx| model.exit_view(cx)),
            // The analysis view is not built: the screen offers none.
            TypingScreenEvent::ViewAnalytics => {}
        });
        let key = (snapshot.generation, view);
        let settings = Arc::clone(settings);
        let uid = keyboard.uid();
        self.open =
            Some(Open { key, uid, screen, settings, host, heatmap_window: 0, drawn: None, _events: events });
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = self.model.read(cx).shown(cx);
        let state = app_state(cx);
        let snapshot = state.session.read(cx).handle().snapshot();
        if view == TypingView::Editor {
            if self.open.take().is_some() {
                cx.notify();
            }
            return;
        }
        if self.open.as_ref().is_none_or(|open| open.key != (snapshot.generation, view)) {
            self.open = None;
            self.open_screen(view, &snapshot, window, cx);
            cx.notify();
        }
        self.tell(&snapshot, window, cx);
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
