// SPDX-License-Identifier: GPL-2.0-or-later
//! Closing the window, and the quit sequence every way out goes through:
//! the session's shutdown, the recorder drained and the services' quit, then
//! the app ends.
//!
//! The first request starts the sequence. A request while it runs ends the
//! app at once, after writing the marker that names the running phase. A
//! sequence that fails writes the marker too and ends the process with a
//! failure.
//!
//! An update installs once the sequence has ended ([`quit_for_update`]): a
//! quit cannot cut it short, and one that ends the app at once installs
//! nothing.

use std::any::Any;
use std::sync::Arc;

use gpui_kit::{App, AppContext as _, Global, Task, Window};
use pipette_services::shutdown::{ExitDecision, MARKER_TIMEOUT, QUIT_DEADLINE, record_interruption};
use tokio::task::JoinError;

use super::{AppState, app_state, startup_failure, window};

/// Set when the quit starts, for the window to stop looking usable.
#[derive(Default)]
pub struct Quitting;

impl Global for Quitting {}

/// Set when the first window could not be opened or the quit sequence failed:
/// the process then ends with a failure.
#[derive(Default)]
struct Failed(bool);

impl Global for Failed {}

/// Whether the quit sequence has run to its end.
#[derive(Default)]
struct Finished(bool);

impl Global for Finished {}

type After = Box<dyn FnOnce(&mut App)>;

/// What runs between the end of the sequence and the end of the app.
#[derive(Default)]
struct AfterSequence(Option<After>);

impl Global for AfterSequence {}

/// What this process holds that only one may, to be given up before an
/// update starts the app again: the single instance.
#[derive(Default)]
struct Held(
    // Only ever dropped.
    #[allow(dead_code)] Option<Box<dyn Any>>,
);

impl Global for Held {}

/// Keeps `held` for the life of the app, or until it starts itself again.
pub fn hold_until_relaunch(held: impl Any, cx: &mut App) {
    cx.set_global(Held(Some(Box::new(held))));
}

/// Drops what [`hold_until_relaunch`] kept.
pub(super) fn release_before_relaunch(cx: &mut App) {
    drop(std::mem::take(cx.default_global::<Held>()));
}

/// Quits as [`request_quit`] does and runs `after` once the sequence has
/// ended. `false`, changing nothing, when the app is already quitting.
pub(super) fn quit_for_update(cx: &mut App, after: impl FnOnce(&mut App) + 'static) -> bool {
    if is_quitting(cx) {
        return false;
    }
    log::info!("[quit] an update asked for the quit");
    cx.set_global(AfterSequence(Some(Box::new(after))));
    request_quit(cx);
    true
}

pub(crate) fn init(cx: &mut App) {
    cx.set_global(Finished::default());
    cx.set_global(Failed::default());
    cx.on_window_closed(|cx, _| window_closed(cx)).detach();
    // An end the system asks for that no request came before (the macOS
    // Dock's Quit, a logout): the sequence runs here, holding the app.
    cx.on_app_quit(|cx| {
        ending(cx);
        async {}
    })
    .detach();
}

/// Whether the app stays when its last window closes: while the tray icon is
/// shown, which can open it again, and on macOS, where an app without windows
/// keeps running.
pub fn keeps_running_without_windows(cx: &App) -> bool {
    cfg!(target_os = "macos") || app_state(cx).tray.read(cx).is_shown()
}

/// What a request to close `window` does: true lets it close, which gives its
/// memory back. While the tray icon can bring it back, one that holds work is
/// hidden with it instead.
pub fn close_requested(window: &mut Window, cx: &mut App) -> bool {
    // A window of its own, such as a refusal's, has no app behind it.
    if !cx.has_global::<AppState>() || is_quitting(cx) || !app_state(cx).tray.read(cx).is_shown() {
        return true;
    }
    if !window::holds_work(window, cx) || !window::hide(window, cx) {
        return true;
    }
    log::info!("[app] the window is hidden; the app keeps running");
    false
}

/// Closes `window`, or hides it ([`close_requested`]).
pub fn close_window(window: &mut Window, cx: &mut App) {
    // What asks for it may be a view of the window, which is not read then.
    window.defer(cx, |window, cx| {
        if close_requested(window, cx) {
            window.remove_window();
        }
    });
}

fn window_closed(cx: &mut App) {
    window::save_window_state(cx);
    if !cx.windows().is_empty() || is_quitting(cx) {
        return;
    }
    if keeps_running_without_windows(cx) {
        window::forget_closed(cx);
        return_memory(cx);
        log::info!("[app] the last window closed; the app keeps running");
    } else {
        request_quit(cx);
    }
}

/// What goes with a window is gone by then.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
const MEMORY_SETTLES: std::time::Duration = std::time::Duration::from_secs(1);

/// Gives what the closed window used back to the system: the heap keeps it
/// otherwise, for a window that may not come for days.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn return_memory(cx: &mut App) {
    cx.background_spawn({
        let timer = cx.background_executor().timer(MEMORY_SETTLES);
        async move {
            timer.await;
            pipette_native::trim_heap();
        }
    })
    .detach();
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn return_memory(_: &mut App) {}

/// Whether the quit has started.
pub fn is_quitting(cx: &App) -> bool {
    app_state(cx).backend().services.quit_guard().is_quitting()
}

/// No window could be opened and there is no tray icon to open one from: the
/// app says why and quits with a failure, rather than run unseen.
pub fn window_failed(reason: &str, cx: &mut App) {
    eprintln!("Pipette could not open its window: {reason}");
    log::error!("[app] the window could not be opened: {reason}");
    cx.set_global(Failed(true));
    let Some(told) = tell_window_failed(reason, cx) else {
        return request_quit(cx);
    };
    cx.spawn(async move |cx| {
        told.await;
        cx.update(failure_told);
    })
    .detach();
}

/// The user has read why a window could not be opened: the app quits, unless a
/// later start of it has opened one since.
pub fn failure_told(cx: &mut App) {
    // A second request would cut the quit sequence short.
    if is_quitting(cx) {
        return;
    }
    if window::main_window(cx).is_some() || window::is_opening(cx) {
        cx.set_global(Failed(false));
        return;
    }
    request_quit(cx);
}

/// Shows the message it is given where the user sees it without a window,
/// and returns once they have. The program sets it; tests have no dialogs.
pub struct FailureNotice(pub Arc<dyn Fn(&str) + Send + Sync>);

impl Global for FailureNotice {}

/// Tells the user that a window could not be opened because of `reason`; the
/// task ends once they have seen it. None without a [`FailureNotice`].
pub(super) fn tell_window_failed(reason: &str, cx: &mut App) -> Option<Task<()>> {
    let show = Arc::clone(&cx.try_global::<FailureNotice>()?.0);
    let message = startup_failure::window_message(reason);
    Some(cx.background_spawn(async move { show(&message) }))
}

/// Whether the process is to end with a failure.
pub fn has_failed(cx: &App) -> bool {
    cx.try_global::<Failed>().is_some_and(|failed| failed.0)
}

/// Whether the quit sequence has run to its end.
pub fn quit_finished(cx: &App) -> bool {
    cx.try_global::<Finished>().is_some_and(|finished| finished.0)
}

/// Quits: the first call runs the quit sequence and then ends the app, a
/// second one ends it at once.
pub fn request_quit(cx: &mut App) {
    window::save_window_state(cx);
    let backend = app_state(cx).backend();
    let guard = backend.services.quit_guard();
    match guard.on_exit_requested() {
        ExitDecision::StartSequence => {
            log::info!("[quit] starting the quit sequence");
            super::typing::before_quit(cx);
            cx.set_global(Quitting);
            let sequence = backend.quit_sequence();
            cx.spawn(async move |cx| {
                let done = sequence.await;
                cx.update(|cx| {
                    if let Err(err) = done {
                        quit_failed(&err, cx);
                    }
                    if let Some(after) = std::mem::take(cx.default_global::<AfterSequence>()).0 {
                        window::save_window_state(cx);
                        after(cx);
                    }
                    cx.set_global(Finished(true));
                    cx.quit();
                });
            })
            .detach();
        }
        ExitDecision::ExitNow => {
            backend.record_interrupted_quit();
            cx.quit();
        }
        ExitDecision::Exit => {
            guard.wait_until_finished(MARKER_TIMEOUT);
            cx.quit();
        }
    }
}

/// A part of the quit sequence failed, so what it was to write may be
/// missing: the marker names the phase and the process ends with a failure.
fn quit_failed(err: &JoinError, cx: &mut App) {
    log::error!("[quit] the quit sequence failed: {err}");
    cx.set_global(Failed(true));
    app_state(cx).backend().record_interrupted_quit();
}

/// The app is ending, whether a quit was asked for or not (the system can end
/// it). After a quit that went through there is nothing left to do; during
/// one, it is recorded as interrupted; with none, the sequence runs on this
/// thread, the marker written first, as the system may end the process before
/// the sequence does.
pub fn ending(cx: &mut App) {
    let backend = app_state(cx).backend();
    let guard = backend.services.quit_guard();
    match guard.on_exit_requested() {
        ExitDecision::StartSequence => {
            log::info!("[quit] the app is ending without a quit request; running the quit sequence");
            window::save_window_state(cx);
            super::typing::before_quit(cx);
            backend.block_on(record_interruption(None, QUIT_DEADLINE, backend.user_data()));
            let sequence = backend.quit_sequence();
            if let Some(Err(err)) = backend.block_on(sequence) {
                quit_failed(&err, cx);
            }
            cx.set_global(Finished(true));
        }
        ExitDecision::ExitNow => backend.record_interrupted_quit(),
        ExitDecision::Exit => guard.wait_until_finished(MARKER_TIMEOUT),
    }
}
