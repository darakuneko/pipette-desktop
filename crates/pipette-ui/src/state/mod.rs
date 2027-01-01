// SPDX-License-Identifier: GPL-2.0-or-later
//! The app's state, as entities that hold no window: it stays while no
//! window is open. A window's views read it and send it commands.

mod analyze;
pub mod app_menu;
mod appearance;
mod autostart;
mod backend;
mod config;
pub mod data_model;
#[cfg(all(unix, feature = "dev-tools"))]
mod dev_virtual;
mod editor;
pub(crate) mod export_folder;
pub mod favorites;
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
mod frame;
pub mod hub;
mod keymap_view;
mod labels;
mod layouts;
mod lifecycle;
pub mod lighting_writer;
pub mod mcp;
pub mod missing_label;
pub(crate) mod motion;
pub mod os;
pub mod packs;
mod pending_writes;
pub mod qmk_form;
pub mod refusal;
mod session;
pub mod settings_notices;
pub mod settings_sync;
pub mod single_instance;
pub mod start;
mod startup_failure;
#[cfg(test)]
#[cfg(target_os = "linux")]
mod test_bus;
pub mod tray;
mod typing;
mod typing_ports;
pub mod updates;
pub mod view_matrix;
mod window;
pub mod window_controls;
pub mod window_geometry;
pub mod window_state;
pub mod window_visibility;
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
pub mod window_x11;

use std::rc::Rc;

use gpui_kit::{App, Entity, Global, Task};
use pipette_services::events::Event;
use tokio::sync::mpsc::UnboundedReceiver;

pub use analyze::{AnalyzeModel, AnalyzeOrigin, AnalyzeSyncApplied, analyze_model};
pub use appearance::{AppearanceModel, BUILTIN_LANGUAGE, PackChoice};
pub use backend::{APP_VERSION, Backend, BackendDeps, BackendError, Inbound};
pub use config::ConfigModel;
pub use editor::{EditorModel, HistoryStep, MAX_SCALE, MIN_SCALE, PopoverTarget, Selected};
pub use keymap_view::{
    UnlockKeys, drawn_keys, drawn_slot, layout_options, layout_values, session_slot, unlock_keys_view,
    walk as walk_keys,
};
pub use labels::{LabelPack, LabelsModel, LayoutChoice, QWERTY_LAYOUT};
pub use layouts::{
    ErrorSource, Errors, ExportAs, FileWatcher, LayoutsModel, Question, SavedEntry, keeps_layouts,
};
pub use lifecycle::{
    FailureNotice, Quitting, close_requested, close_window, ending, failure_told, has_failed,
    hold_until_relaunch, is_quitting, keeps_running_without_windows, quit_finished, request_quit,
    window_failed,
};
pub use pending_writes::{PendingWrites, pending_writes};
pub use session::{Counted, FRAME, SessionModel};
pub(crate) use typing::SyncApplied;
pub use typing::{TypingModel, TypingView, typing_model};
pub(crate) use typing_ports::{CONSENT_KEY, ports as typing_ports};
pub(crate) use window::bounds_changed;
pub use window::{is_hidden, main_window, open_first_window, open_main_window, reveal, save_window_state};

/// The entities of the app's state.
pub struct AppState {
    backend: Rc<Backend>,
    pub session: Entity<SessionModel>,
    pub config: Entity<ConfigModel>,
    pub appearance: Entity<AppearanceModel>,
    pub labels: Entity<LabelsModel>,
    pub editor: Entity<EditorModel>,
    pub layouts: Entity<LayoutsModel>,
    pub tray: Entity<tray::TrayModel>,
    autostart: Rc<dyn Fn(bool)>,
    visibility: window_visibility::Hider,
    leaves_full_screen_to_hide: bool,
    reduced_motion: motion::ReducedMotion,
    _inbound: Task<()>,
}

impl Global for AppState {}

impl AppState {
    pub fn backend(&self) -> Rc<Backend> {
        Rc::clone(&self.backend)
    }
}

/// The app's state; [`init`] must have run.
pub fn app_state(cx: &App) -> &AppState {
    cx.global::<AppState>()
}

/// Builds the entities on `backend`, applies the stored theme, language, zoom
/// and sign-in entry, puts the tray up when it is on, and follows what arrives
/// in `inbound`. [`crate::app::init`] must have run.
pub fn init(backend: Backend, mut inbound: UnboundedReceiver<Inbound>, os: os::OsHooks, cx: &mut App) {
    let backend = Rc::new(backend);
    let stores = backend.services.stores.clone();
    let session = SessionModel::new(backend.session.clone(), cx);
    let config = ConfigModel::new(backend.config.clone(), cx);
    let appearance = AppearanceModel::new(stores.clone(), config.clone(), session.clone(), cx);
    let stores_of_layouts = stores.clone();
    let labels = LabelsModel::new(stores, cx);
    let editor = EditorModel::new(session.clone(), cx);
    let layouts = LayoutsModel::new(session.clone(), stores_of_layouts, cx);
    let tray = tray::TrayModel::new(os.tray, session.clone(), config.clone(), cx);
    let autostart: Rc<dyn Fn(bool)> = os.autostart.into();
    let (visibility, leaves_full_screen_to_hide) = (os.visibility, os.leaves_full_screen_to_hide);
    let reduced_motion = os.reduced_motion;
    match backend.config.get("autoLaunch") {
        Ok(stored) => autostart(stored.is_some_and(|value| value.is_truthy())),
        // Not taken as off: that would remove the entry over a read error.
        Err(err) => log::error!("[app-config] failed to read autoLaunch: {err}"),
    }
    let inbound = cx.spawn(async move |cx| {
        while let Some(message) = inbound.recv().await {
            cx.update(|cx| receive(message, cx));
        }
    });
    cx.set_global(AppState {
        backend,
        session,
        config,
        appearance,
        labels,
        editor,
        layouts,
        tray,
        autostart,
        visibility,
        leaves_full_screen_to_hide,
        reduced_motion,
        _inbound: inbound,
    });
    lifecycle::init(cx);
    if cfg!(target_os = "macos") {
        app_menu::install(cx);
    }
    // Before the typing model, which asks it while restoring a view.
    analyze::init(cx);
    typing::init(cx);
    mcp::init(cx);
}

fn receive(message: Inbound, cx: &mut App) {
    match message {
        Inbound::Service(event) => service_event(&event, cx),
        Inbound::Config(key, value) => {
            let state = app_state(cx);
            let (config, backend) = (state.config.clone(), state.backend());
            if key == "autoSync" {
                backend.refresh_sync_readiness();
            }
            if key == "autoLaunch" {
                (app_state(cx).autostart.clone())(value.is_truthy());
            }
            if key == "debugMode" {
                start::apply_debug_mode(value.is_truthy());
            }
            config.update(cx, |config, cx| config.changed(&key, value, cx));
        }
        Inbound::Quit(_) => request_quit(cx),
        Inbound::Tray(event) => {
            let tray = app_state(cx).tray.clone();
            tray.update(cx, |tray, cx| tray.on_event(event, cx));
        }
        Inbound::SecondLaunch => {
            log::info!("[app] the app was launched again");
            if !is_quitting(cx) {
                show_window(cx);
            }
        }
    }
}

/// Shows the window because the user asked for the app: a second launch, or
/// the Dock icon. It then stays, also after a launch into the tray.
pub fn show_window(cx: &mut App) {
    let tray = app_state(cx).tray.clone();
    tray.update(cx, |tray, _| tray.end_launch());
    reveal(cx);
}

fn service_event(event: &Event, cx: &mut App) {
    settings_sync::service_event(event, cx);
    let state = app_state(cx);
    state.backend().forward(event);
    let (appearance, labels) = (state.appearance.clone(), state.labels.clone());
    if let Event::SyncUnitApplied { sync_unit } = event {
        typing::sync_applied(sync_unit, cx);
        analyze::sync_applied(sync_unit, cx);
        let state = app_state(cx);
        let layouts = state.layouts.clone();
        layouts.update(cx, |layouts, cx| layouts.sync_applied(sync_unit, cx));
    }
    let (packs, key_labels) = match event {
        Event::I18nPackChanged | Event::ThemePackChanged => (true, false),
        Event::SyncUnitApplied { sync_unit } => (
            sync_unit.starts_with("i18n/") || sync_unit.starts_with("themes/"),
            sync_unit.starts_with("key-labels"),
        ),
        Event::SyncPendingStatus(_) | Event::SyncFormatStatusChanged(_) | Event::SyncProgress(_) => {
            (false, false)
        }
    };
    if packs {
        appearance.update(cx, |appearance, cx| appearance.packs_changed(cx));
    }
    if key_labels {
        labels.update(cx, |labels, cx| labels.reload(cx));
    }
}
