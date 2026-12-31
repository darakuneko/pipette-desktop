// SPDX-License-Identifier: GPL-2.0-or-later
//! The MCP integration: the bridge's socket while `mcpEnabled` is on
//! (`pipette_services::mcp`), the tools that answer its requests
//! (`pipette_mcp_tools`), and the change that waits for the user's approval
//! (`approval-store.ts`). It holds no window: requests are answered while
//! none is open, and one that needs the user brings the window up.
//!
//! The tools run on the services' runtime and reach this side by messages
//! ([`Port`]), so that they never wait for the main thread.

use crate::state::pending_writes;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui_kit::{App, AppContext as _, Context, Entity, Global, Subscription, Task};
use pipette_app_config::AppConfigStore;
use pipette_entry_store::sanitize_filename;
use pipette_fs::write_user_file;
use pipette_keyboard_stores::{TYPING_TEXT_SYNC_UNIT, settings_sync_unit, snapshots_sync_unit};
use pipette_mcp_tools::{
    Answer, AppPort, ApprovalRequest, Cancel, Changed, Export, ExportFormat, Exported, McpTools,
    McpToolsDeps, Outcome,
};
use pipette_services::Services;
use pipette_services::events::Event;
use pipette_services::mcp::{Forwarded, McpBridge, McpStatus, McpUi, install_from_app_image, shows_window};
use pipette_stats::LocalZone;
use tokio::runtime::Handle;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::oneshot;

use super::{APP_VERSION, Inbound, app_state, reveal};
use crate::pdf::{self, KeymapSheet};

/// The app config keys of the integration.
const ENABLED: &str = "mcpEnabled";
const AUTO_APPROVE: &str = "mcpAutoApprove";
const HIDE_AUTO: &str = "mcpHideAutoApproveButton";
/// How often the bridge's state is read while a view shows it.
const STATUS_EVERY: Duration = Duration::from_secs(2);

/// What the tools ask of the main thread.
enum Message {
    Ask {
        id: u64,
        request: ApprovalRequest,
        answer: Option<oneshot::Sender<Outcome>>,
    },
    /// The tool gave up on request `id`.
    Dismiss(u64),
    Done,
    Export(Export, oneshot::Sender<Exported>),
    Changed(Changed),
    /// A write arrived that waits for the user.
    Show,
}

fn auto_approves(config: &AppConfigStore) -> bool {
    matches!(config.get(AUTO_APPROVE), Ok(Some(pipette_app_config::Value::Bool(true))))
}

struct Port {
    send: UnboundedSender<Message>,
    services: Arc<Services>,
    config: Arc<AppConfigStore>,
    ids: AtomicU64,
}

impl Port {
    fn tell(&self, message: Message) {
        // The receiver is gone only once the app is ending.
        let _ = self.send.send(message);
    }
}

/// Takes its request down when the tool stops waiting for the answer.
struct Waiting {
    send: UnboundedSender<Message>,
    id: u64,
    answered: bool,
}

impl Drop for Waiting {
    fn drop(&mut self) {
        if !self.answered {
            let _ = self.send.send(Message::Dismiss(self.id));
        }
    }
}

impl AppPort for Port {
    fn approve(&self, request: ApprovalRequest, _: String, cancel: Cancel) -> Answer<Outcome> {
        let id = self.ids.fetch_add(1, Ordering::Relaxed);
        if auto_approves(&self.config) {
            self.tell(Message::Ask { id, request, answer: None });
            return Box::pin(async { Outcome::Approved });
        }
        let (answer, answered) = oneshot::channel();
        self.tell(Message::Ask { id, request, answer: Some(answer) });
        let waiting = Waiting { send: self.send.clone(), id, answered: false };
        Box::pin(async move {
            // The whole guard is the future's: capturing its field alone
            // would drop it here.
            let mut waiting = waiting;
            tokio::select! {
                outcome = answered => {
                    waiting.answered = true;
                    outcome.unwrap_or(Outcome::Disconnected)
                }
                () = cancel.cancelled() => Outcome::Cancelled,
            }
        })
    }

    fn approval_done(&self) {
        self.tell(Message::Done);
    }

    fn export(&self, export: Export) -> Answer<Exported> {
        let (answer, answered) = oneshot::channel();
        self.tell(Message::Export(export, answer));
        Box::pin(async { answered.await.unwrap_or(Exported::Cancelled) })
    }

    fn changed(&self, changed: Changed) {
        self.tell(Message::Changed(changed));
    }

    fn quitting(&self) -> bool {
        self.services.quit_guard().is_quitting()
    }
}

/// The bridge's side of the tools: each request runs as a task, which the
/// bridge can cancel.
struct Forward {
    tools: Arc<McpTools>,
    runtime: Handle,
    config: Arc<AppConfigStore>,
    send: UnboundedSender<Message>,
    bridge: OnceLock<Weak<McpBridge>>,
    running: Arc<Mutex<HashMap<u64, Cancel>>>,
}

impl McpUi for Forward {
    fn forward(&self, request: &Forwarded) {
        let Some(bridge) = self.bridge.get().and_then(Weak::upgrade) else { return };
        let cancel = Cancel::new();
        self.running.lock().unwrap_or_else(PoisonError::into_inner).insert(request.id, cancel.clone());
        let (tools, config, send) = (Arc::clone(&self.tools), Arc::clone(&self.config), self.send.clone());
        let (running, request) = (Arc::clone(&self.running), request.clone());
        // The config is read in the task: a settings change holds its lock
        // while it turns the bridge off, which waits for the lock held here.
        drop(self.runtime.spawn(async move {
            if shows_window(&request, &config) {
                let _ = send.send(Message::Show);
            }
            if bridge.is_waiting(request.id) {
                match tools.run(&request.tool, &request.args, cancel).await {
                    Ok(result) => bridge.respond(request.id, Some(result), None),
                    Err(error) => bridge.respond(request.id, None, Some(error)),
                }
            }
            running.lock().unwrap_or_else(PoisonError::into_inner).remove(&request.id);
        }));
    }

    fn cancel(&self, id: u64) {
        if let Some(cancel) = self.running.lock().unwrap_or_else(PoisonError::into_inner).remove(&id) {
            cancel.cancel();
        }
    }
}

/// The change an MCP client asks for, as the approval window shows it.
pub struct Approval {
    /// Distinct for each request shown.
    pub id: u64,
    pub request: ApprovalRequest,
    /// Approved and being written.
    pub applying: bool,
    /// Approved without asking.
    pub auto: bool,
    /// Whether the button and box of auto approval are offered; taken when
    /// the request opens, so that the box can be unchecked again.
    pub offer_auto: bool,
    /// The unlock dialog was open when the write began, so this window, drawn
    /// above it, is left out until it closes.
    pub behind_unlock: bool,
    answer: Option<oneshot::Sender<Outcome>>,
}

pub struct McpModel {
    bridge: Arc<McpBridge>,
    approval: Option<Approval>,
    status: Option<McpStatus>,
    /// The window was brought up for the unlock the write waits for.
    shown_for_unlock: bool,
    _messages: Task<()>,
    _subscriptions: Vec<Subscription>,
}

struct Held(Entity<McpModel>);

impl Global for Held {}

fn unlock_open(cx: &App) -> bool {
    app_state(cx).session.read(cx).snapshot().unlock.is_some()
}

/// Builds the bridge and the tools, and serves the socket while the
/// integration is on.
pub(super) fn init(cx: &mut App) {
    let state = app_state(cx);
    let (backend, session, config) = (state.backend(), state.session.clone(), state.config.clone());
    let Some(runtime) = backend.runtime() else { return };
    let (send, messages) = unbounded_channel();
    let port = Arc::new(Port {
        send: send.clone(),
        services: Arc::clone(&backend.services),
        config: Arc::clone(&backend.config),
        ids: AtomicU64::new(1),
    });
    let tools = Arc::new(McpTools::new(McpToolsDeps {
        session: backend.session.clone(),
        services: Arc::clone(&backend.services),
        app: port,
        zone: LocalZone::system(),
        now_ms: Arc::new(|| {
            let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
            since.as_millis() as f64
        }),
        app_version: APP_VERSION.to_owned(),
    }));
    let forward = Arc::new(Forward {
        tools,
        runtime: runtime.clone(),
        config: Arc::clone(&backend.config),
        send,
        bridge: OnceLock::new(),
        running: Arc::default(),
    });
    let bridge = Arc::new(McpBridge::new(backend.user_data(), runtime, Arc::clone(&forward) as _));
    // Set once, here.
    let _ = forward.bridge.set(Arc::downgrade(&bridge));
    bridge.set_ready(true);
    bridge.set_enabled(config.read(cx).flag(ENABLED));

    let ending = Arc::clone(&bridge);
    // Once the quit sequence is done; requests are answered until then.
    cx.on_app_quit(move |_| {
        ending.set_enabled(false);
        async {}
    })
    .detach();

    let model = cx.new(|cx| {
        let subscriptions = vec![
            cx.observe(&config, |this: &mut McpModel, config, cx| {
                this.bridge.set_enabled(config.read(cx).flag(ENABLED));
            }),
            cx.observe(&session, |this: &mut McpModel, _, cx| this.follow_unlock(cx)),
        ];
        McpModel {
            bridge,
            approval: None,
            status: None,
            shown_for_unlock: false,
            _messages: take(messages, cx),
            _subscriptions: subscriptions,
        }
    });
    cx.set_global(Held(model));
}

fn take(mut messages: UnboundedReceiver<Message>, cx: &mut Context<McpModel>) -> Task<()> {
    cx.spawn(async move |this, cx| {
        while let Some(message) = messages.recv().await {
            if this.update(cx, |this, cx| this.receive(message, cx)).is_err() {
                break;
            }
        }
    })
}

/// The model; [`super::init`] must have run.
pub fn mcp_model(cx: &App) -> Option<Entity<McpModel>> {
    cx.try_global::<Held>().map(|held| held.0.clone())
}

/// Brings the window up once the caller's own update is over.
fn reveal_later(cx: &mut App) {
    cx.defer(|cx| {
        if !super::is_quitting(cx) {
            reveal(cx);
        }
    });
}

impl McpModel {
    pub fn approval(&self) -> Option<&Approval> {
        self.approval.as_ref()
    }

    /// The bridge's state, as last read for a view ([`Self::watch_status`]).
    pub fn status(&self) -> Option<&McpStatus> {
        self.status.as_ref()
    }

    fn receive(&mut self, message: Message, cx: &mut Context<Self>) {
        match message {
            Message::Ask { id, request, answer } => self.ask(id, request, answer, cx),
            Message::Dismiss(id) => {
                if self.approval.as_ref().is_some_and(|a| a.id == id) {
                    self.approval = None;
                    cx.notify();
                }
            }
            Message::Done => {
                if self.approval.as_ref().is_some_and(|a| a.applying) {
                    self.approval = None;
                    cx.notify();
                }
            }
            Message::Export(export, answer) => self.export(export, answer, cx),
            Message::Changed(changed) => Self::changed(changed, cx),
            Message::Show => reveal_later(cx),
        }
    }

    fn ask(
        &mut self,
        id: u64,
        request: ApprovalRequest,
        answer: Option<oneshot::Sender<Outcome>>,
        cx: &mut Context<Self>,
    ) {
        if let Some(earlier) = self.approval.take().and_then(|a| a.answer) {
            let _ = earlier.send(Outcome::Superseded);
        }
        let auto = answer.is_none();
        let config = app_state(cx).config.read(cx);
        let offer_auto = !auto && config.value(HIDE_AUTO) != Some(&pipette_js_json::Value::Bool(true));
        self.shown_for_unlock = false;
        self.approval = Some(Approval {
            id,
            request,
            applying: auto,
            auto,
            offer_auto,
            behind_unlock: auto && unlock_open(cx),
            answer,
        });
        if !auto {
            reveal_later(cx);
        }
        cx.notify();
    }

    /// An auto approved write leaves the window where it was, but the unlock
    /// it waits for needs the user.
    fn follow_unlock(&mut self, cx: &mut Context<Self>) {
        let open = unlock_open(cx);
        let Some(approval) = &mut self.approval else { return };
        if !open {
            if std::mem::take(&mut approval.behind_unlock) {
                cx.notify();
            }
            return;
        }
        if approval.applying && !std::mem::replace(&mut self.shown_for_unlock, true) {
            reveal_later(cx);
        }
    }

    /// Approve: the write starts.
    pub fn approve(&mut self, cx: &mut Context<Self>) {
        let open = unlock_open(cx);
        let Some(approval) = &mut self.approval else { return };
        let Some(answer) = approval.answer.take() else { return };
        approval.applying = true;
        approval.behind_unlock = open;
        let _ = answer.send(Outcome::Approved);
        self.follow_unlock(cx);
        cx.notify();
    }

    /// Approves, and turns auto approval on.
    pub fn approve_always(&mut self, cx: &mut Context<Self>) {
        let config = app_state(cx).config.clone();
        config.update(cx, |config, cx| config.set(AUTO_APPROVE, pipette_js_json::Value::Bool(true), cx));
        self.approve(cx);
    }

    /// Reject, the close button and Escape.
    pub fn reject(&mut self, cx: &mut Context<Self>) {
        if self.approval.as_ref().is_none_or(|a| a.applying) {
            return;
        }
        if let Some(answer) = self.approval.take().and_then(|a| a.answer) {
            let _ = answer.send(Outcome::Rejected);
        }
        cx.notify();
    }

    /// "Don't show the auto-approve button again".
    pub fn set_hide_auto(&mut self, hide: bool, cx: &mut Context<Self>) {
        let config = app_state(cx).config.clone();
        config.update(cx, |config, cx| config.set(HIDE_AUTO, pipette_js_json::Value::Bool(hide), cx));
        cx.notify();
    }

    /// Tells the views that read what a tool wrote, as after a sync merge.
    fn changed(changed: Changed, cx: &mut Context<Self>) {
        let sync_unit = match changed {
            Changed::Settings(uid) => settings_sync_unit(&uid),
            Changed::Snapshots(uid) => snapshots_sync_unit(&uid),
            Changed::PracticeTexts => TYPING_TEXT_SYNC_UNIT.to_owned(),
            // The keyboard's snapshot holds the values.
            Changed::Lighting => return,
        };
        let inbound = app_state(cx).backend().inbound();
        let _ = inbound.send(Inbound::Service(Event::SyncUnitApplied { sync_unit }));
    }

    fn export(&mut self, export: Export, answer: oneshot::Sender<Exported>, cx: &mut Context<Self>) {
        let format = export.format;
        let suffix = match format {
            ExportFormat::KeymapC => "_keymap.c",
            ExportFormat::Pdf => ".pdf",
            ExportFormat::Vil => ".vil",
        };
        let bytes = match (export.text, format) {
            (Some(text), _) => text.into_bytes(),
            (None, ExportFormat::Pdf) => {
                let keyboard = &export.keyboard;
                // The tool names the file `{device}_current`.
                let device = export.file_name.strip_suffix("_current").unwrap_or(&export.file_name);
                let sheet =
                    KeymapSheet::of_keyboard(&keyboard.data, &keyboard.layout.keys, &keyboard.table, device);
                pdf::keymap(&sheet, &pdf::stamp_now()).to_bytes()
            }
            (None, _) => {
                let _ = answer.send(Exported::Failed("there is nothing to write".to_owned()));
                return;
            }
        };
        let name = format!("{}{suffix}", sanitize_filename(&export.file_name));
        reveal_later(cx);
        let writes = pending_writes(cx);
        cx.spawn(async move |_, cx| {
            let start = std::env::home_dir().unwrap_or_else(|| ".".into());
            let chosen = cx.update(|cx| cx.prompt_for_new_path(&start, Some(&name)));
            let exported = match chosen.await {
                // The dialog has asked before a file that exists is taken.
                Ok(Ok(Some(path))) => {
                    let write = move || match write_user_file(&path, &bytes) {
                        Ok(()) => Exported::Saved(Some(path.to_string_lossy().into_owned())),
                        Err(err) => Exported::Failed(err.to_string()),
                    };
                    writes.spawn(cx.background_executor(), async move { write() }).await
                }
                Ok(Ok(None)) => Exported::Cancelled,
                Ok(Err(err)) => Exported::Failed(err.to_string()),
                Err(err) => Exported::Failed(err.to_string()),
            };
            let _ = answer.send(exported);
        })
        .detach();
    }

    /// Reads the bridge's state now and then for as long as the task is kept.
    pub fn watch_status(&mut self, cx: &mut Context<Self>) -> Task<()> {
        let bridge = Arc::clone(&self.bridge);
        cx.spawn(async move |this, cx| {
            loop {
                // It looks at the sidecar's files.
                let read = Arc::clone(&bridge);
                let status = cx.background_spawn(async move { read.status() }).await;
                let shown = this.update(cx, |this, cx| {
                    if this.status.as_ref() != Some(&status) {
                        this.status = Some(status);
                        cx.notify();
                    }
                });
                if shown.is_err() {
                    break;
                }
                cx.background_executor().timer(STATUS_EVERY).await;
            }
        })
    }
}

/// Installs the AppImage's sidecar: its path, or why it was not installed.
pub fn install_sidecar(cx: &App) -> Task<Result<String, String>> {
    cx.background_spawn(async {
        let result = install_from_app_image();
        match result.path {
            Some(path) if result.success => Ok(path),
            _ => Err(result.error.unwrap_or_default()),
        }
    })
}
