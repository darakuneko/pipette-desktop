// SPDX-License-Identifier: GPL-2.0-or-later
//! The tray icon as the app keeps it: shown while `trayResident` is on, its
//! texts from the session, and what follows from whether it is shown. Only a
//! shown icon lets the app stay without a window, and only with one does a
//! launch with `startInTray` open none.

pub mod status;

#[cfg(target_os = "linux")]
pub(super) mod linux;
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub(super) mod native;

use std::time::Duration;

use gpui_kit::{App, AppContext as _, Context, Entity, Subscription, Task};
use pipette_session::{Connection, Mode, Snapshot};

use self::status::TrayStatus;
use super::config::ConfigModel;
use super::os::{TrayEvent, TrayPort};
use super::session::{Counted, SessionModel};
use super::{lifecycle, window};

/// How often the counters of a recording are sent at most.
const COUNTER_INTERVAL: Duration = Duration::from_secs(1);
/// How long a launch into the tray waits for the icon before it opens the
/// window.
const LAUNCH_WAIT: Duration = Duration::from_secs(5);

/// Where a launch with `startInTray` is.
enum Launch {
    /// Not started in the tray, or past it.
    Done,
    /// Waiting to know whether the icon is shown.
    Waiting { _timer: Task<()> },
    /// No window was opened.
    Hidden,
    /// The window was opened for the unlock dialog only.
    Unlocking,
}

pub struct TrayModel {
    session: Entity<SessionModel>,
    port: Box<dyn TrayPort>,
    /// The current showing of the icon; answers to an earlier one are dropped.
    generation: u64,
    wanted: bool,
    shown: bool,
    /// What was last given to the icon.
    sent: TrayStatus,
    /// The pending update of the counters.
    counters: Option<Task<()>>,
    launch: Launch,
    failure_logged: bool,
    _subscriptions: [Subscription; 3],
}

/// The status of a snapshot: a connected keyboard's name (not a dummy or a
/// file) and the recording's counters.
pub fn status_of(snapshot: &Snapshot) -> TrayStatus {
    let keyboard_name = match &snapshot.connection {
        Connection::Connected { device, mode: Mode::Device } => Some(device.info.product_name.clone()),
        _ => None,
    };
    let recording = snapshot.recording;
    // Counts of keystrokes stay far below what a double holds exactly.
    TrayStatus {
        keyboard_name,
        recording: recording.recording,
        count: recording.keystrokes as f64,
        kpm: recording.keystrokes_per_minute as f64,
    }
}

impl TrayModel {
    pub(super) fn new(
        port: Box<dyn TrayPort>,
        session: Entity<SessionModel>,
        config: Entity<ConfigModel>,
        cx: &mut App,
    ) -> Entity<Self> {
        cx.new(|cx| {
            let subscriptions = [
                cx.observe(&session, |this: &mut Self, _, cx| this.follow_session(cx)),
                cx.subscribe(&session, |this: &mut Self, _, _: &Counted, cx| this.follow_status(cx)),
                cx.observe(&config, |this: &mut Self, config, cx| {
                    let wanted = config.read(cx).flag("trayResident");
                    this.set_wanted(wanted, cx);
                }),
            ];
            let sent = status_of(session.read(cx).snapshot());
            let wanted = config.read(cx).flag("trayResident");
            let mut this = Self {
                session,
                port,
                generation: 0,
                wanted: false,
                shown: false,
                sent,
                counters: None,
                launch: Launch::Done,
                failure_logged: false,
                _subscriptions: subscriptions,
            };
            this.set_wanted(wanted, cx);
            this
        })
    }

    /// Whether the icon is really shown.
    pub fn is_shown(&self) -> bool {
        self.shown
    }

    /// What the icon shows.
    pub fn status(&self) -> &TrayStatus {
        &self.sent
    }

    fn set_wanted(&mut self, wanted: bool, cx: &mut Context<Self>) {
        if wanted == self.wanted {
            return;
        }
        self.wanted = wanted;
        self.generation += 1;
        if wanted {
            self.port.show(self.generation, &self.sent);
        } else {
            self.port.remove();
            self.shown = false;
            self.launch = Launch::Done;
            // A window that only the tray could bring back is opened.
            cx.defer(open_window_if_none);
        }
        cx.notify();
    }

    /// Opens no window until the icon has answered: a launch into the tray.
    /// The window opens if the icon is not shown.
    pub(super) fn hold_launch(&mut self, cx: &mut Context<Self>) {
        if self.shown {
            self.launch = Launch::Hidden;
            return;
        }
        let wait = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(LAUNCH_WAIT).await;
            let _ = this.update(cx, |this, cx| {
                if matches!(this.launch, Launch::Waiting { .. }) {
                    log::warn!("[tray] no answer from the tray; opening the window");
                    this.launch = Launch::Done;
                    cx.defer(open_window_if_none);
                }
            });
        });
        self.launch = Launch::Waiting { _timer: wait };
    }

    /// The user asked for the window: it stays, whatever was opening it.
    pub(super) fn end_launch(&mut self) {
        self.launch = Launch::Done;
    }

    pub(super) fn on_event(&mut self, event: TrayEvent, cx: &mut Context<Self>) {
        match event {
            TrayEvent::Shown { generation } => {
                if generation != self.generation || !self.wanted {
                    return;
                }
                self.shown = true;
                // The status may have changed while the icon was being made.
                self.port.update(&self.sent);
                if matches!(self.launch, Launch::Waiting { .. }) {
                    log::info!("[tray] started in the tray");
                    self.launch = Launch::Hidden;
                    self.follow_unlock(cx);
                }
            }
            TrayEvent::Unavailable { generation, reason } => {
                if generation != self.generation {
                    return;
                }
                // Loud the first time only: a desktop without a tray says so
                // at every restart of its shell.
                let level = if std::mem::replace(&mut self.failure_logged, true) {
                    log::Level::Debug
                } else {
                    log::Level::Warn
                };
                log::log!(level, "[tray] the tray icon is not shown: {reason}");
                self.shown = false;
                self.launch = Launch::Done;
                cx.defer(open_window_if_none);
            }
            TrayEvent::Show => {
                self.end_launch();
                cx.defer(window::reveal);
            }
            TrayEvent::Quit => cx.defer(lifecycle::request_quit),
        }
        cx.notify();
    }

    fn follow_session(&mut self, cx: &mut Context<Self>) {
        self.follow_status(cx);
        self.follow_unlock(cx);
    }

    /// A new name or recording state is sent at once, counters that moved
    /// once a second at most.
    fn follow_status(&mut self, cx: &mut Context<Self>) {
        let next = status_of(self.session.read(cx).snapshot());
        if next == self.sent {
            return;
        }
        if next.keyboard_name != self.sent.keyboard_name || next.recording != self.sent.recording {
            self.counters = None;
            self.send(next);
        } else if self.counters.is_none() {
            self.counters = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(COUNTER_INTERVAL).await;
                let _ = this.update(cx, |this, cx| {
                    this.counters = None;
                    let latest = status_of(this.session.read(cx).snapshot());
                    if latest != this.sent {
                        this.send(latest);
                    }
                });
            }));
        }
    }

    fn send(&mut self, status: TrayStatus) {
        self.sent = status;
        if self.wanted {
            self.port.update(&self.sent);
        }
    }

    /// Started in the tray, the window opens for the unlock dialog and goes
    /// again with it, unless the user asked for it in the meantime.
    fn follow_unlock(&mut self, cx: &mut Context<Self>) {
        let prompting = self.session.read(cx).snapshot().unlock.is_some();
        match self.launch {
            Launch::Hidden if prompting => {
                if window::is_shown(cx) {
                    self.launch = Launch::Done;
                } else {
                    self.launch = Launch::Unlocking;
                    cx.defer(window::reveal);
                }
            }
            Launch::Unlocking if !prompting => {
                // A window still on its way is closed at the next snapshot.
                if let Some(handle) = window::main_window(cx) {
                    self.launch = Launch::Done;
                    cx.defer(move |cx| {
                        if let Err(err) =
                            handle.update(cx, |_, window, cx| lifecycle::close_window(window, cx))
                        {
                            log::warn!("The window could not be closed: {err}");
                        }
                    });
                }
            }
            _ => {}
        }
    }
}

/// Brings a window up when there is none and the app is not ending.
fn open_window_if_none(cx: &mut App) {
    if !window::is_shown(cx) && !lifecycle::is_quitting(cx) {
        window::reveal(cx);
    }
}
