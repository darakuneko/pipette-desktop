// SPDX-License-Identifier: GPL-2.0-or-later
//! The app's side of the MCP integration: while the bridge is enabled
//! (the app config's `mcpEnabled`), a local socket (server.rs) takes requests from
//! the MCP sidecar and hands each to the user interface ([`McpUi`]), which
//! runs the tool and answers with [`McpBridge::respond`]. The interface says
//! when it can take requests ([`McpBridge::set_ready`]); until then they are
//! answered "not ready". A write request waits for the user's approval there
//! unless the app config's `mcpAutoApprove` is on ([`shows_window`]).

pub mod backups;
mod hub;
mod protocol;
mod server;
mod sidecar;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use pipette_app_config::{AppConfigStore, Value as ConfigValue};
use serde::Serialize;
use serde_json::Value;
use tokio::runtime::Handle;
use tokio::sync::watch;
use tokio::task::JoinHandle;

pub use hub::Forwarded;
pub use protocol::ToolKind;
pub use sidecar::{McpInstallResult, install_from_app_image};

use self::hub::Hub;
use self::protocol::{BridgeError, ErrorCode};

/// The user interface as the bridge sees it. Both methods are called from
/// the bridge's tasks and from whoever calls the bridge, and `forward` under
/// the request table's lock, so they queue their work and return: they must
/// not wait for another thread, nor call back into the bridge.
pub trait McpUi: Send + Sync {
    /// Hands `request` to the interface. By the time the queued work runs,
    /// the request may have ended ([`McpBridge::is_waiting`]).
    fn forward(&self, request: &Forwarded);

    /// Request `id` ended without an answer: the interface stops working on
    /// it.
    fn cancel(&self, id: u64);
}

/// The bridge: the requests in flight and the socket, when enabled.
pub struct McpBridge {
    hub: Arc<Hub>,
    user_data: PathBuf,
    runtime: Handle,
    state: Mutex<BridgeState>,
}

#[derive(Default)]
struct BridgeState {
    running: Option<Running>,
    /// The last listener's task, which the next one waits for before it
    /// binds, so an old task never meets the new socket or pipe.
    previous: Option<JoinHandle<()>>,
}

/// The socket being served; dropping `stop` (or sending true) ends it.
struct Running {
    stop: watch::Sender<bool>,
    listening: Arc<AtomicBool>,
    /// Why the socket could not be served, once it failed.
    error: Arc<Mutex<Option<String>>>,
}

impl McpBridge {
    /// The bridge of `user_data`, serving on `runtime` once enabled. It
    /// starts disabled, with the interface not ready.
    pub fn new(user_data: &Path, runtime: Handle, ui: Arc<dyn McpUi>) -> Self {
        let cancel = Arc::clone(&ui);
        Self {
            hub: Arc::new(Hub::with_cancel(move |request| ui.forward(request), move |id| cancel.cancel(id))),
            user_data: user_data.to_path_buf(),
            runtime,
            state: Mutex::new(BridgeState::default()),
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, BridgeState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts serving the socket with a new token, or stops serving it and
    /// removes its files. Starting twice or stopping twice does nothing.
    pub fn set_enabled(&self, enabled: bool) {
        let mut state = self.state();
        if enabled == state.running.is_some() {
            return;
        }
        if !enabled {
            if let Some(stopped) = state.running.take() {
                let _ = stopped.stop.send(true);
            }
            self.hub.close("MCP integration was turned off");
            server::remove_files(&self.user_data);
            log::info!("[mcp] stopped");
            return;
        }
        let (stop, stop_rx) = watch::channel(false);
        let listening = Arc::new(AtomicBool::new(false));
        let error = Arc::new(Mutex::new(None));
        let token = match server::new_token().and_then(|token| {
            server::write_token(&self.user_data, &token)?;
            Ok(token)
        }) {
            Ok(token) => token,
            Err(err) => {
                log::error!("[mcp] failed to write the token: {err}");
                *error.lock().unwrap_or_else(PoisonError::into_inner) = Some(err.to_string());
                state.running = Some(Running { stop, listening, error });
                return;
            }
        };
        let generation = self.hub.open();
        let previous = state.previous.take();
        let (hub, user_data) = (Arc::clone(&self.hub), self.user_data.clone());
        let (flag, failed) = (Arc::clone(&listening), Arc::clone(&error));
        state.previous = Some(self.runtime.spawn(async move {
            if let Some(previous) = previous {
                let _ = previous.await;
            }
            if let Err(err) =
                server::listen(user_data, hub, Arc::from(token), generation, stop_rx, &flag).await
            {
                log::error!("[mcp] the socket failed: {err}");
                *failed.lock().unwrap_or_else(PoisonError::into_inner) = Some(err.to_string());
            }
            flag.store(false, Ordering::SeqCst);
        }));
        state.running = Some(Running { stop, listening, error });
        log::info!("[mcp] started");
    }

    /// The interface takes requests (true), or stopped taking them (false:
    /// those it had will never be answered, so they end now). Never waits.
    pub fn set_ready(&self, ready: bool) {
        self.hub.set_ready(ready);
    }

    /// The interface's answer to request `id`: `error` when its handler
    /// failed, otherwise `result`. An answer nobody waits for (timed out) is
    /// dropped.
    pub fn respond(&self, id: u64, result: Option<Value>, error: Option<String>) {
        let outcome = match error {
            Some(message) => Err(BridgeError::new(ErrorCode::ToolFailed, message)),
            None => Ok(result.unwrap_or(Value::Null)),
        };
        if !self.hub.respond(id, outcome) {
            log::debug!("[mcp] an answer to request {id} came after it ended");
        }
    }

    /// Whether request `id` still waits for its answer.
    pub fn is_waiting(&self, id: u64) -> bool {
        self.hub.is_waiting(id)
    }

    pub fn status(&self) -> McpStatus {
        let state = self.state();
        let running = state.running.as_ref();
        McpStatus {
            listening: running.is_some_and(|r| r.listening.load(Ordering::SeqCst)),
            error: running.and_then(|r| r.error.lock().unwrap_or_else(PoisonError::into_inner).clone()),
            clients: self.hub.clients(),
            endpoint: server::endpoint(&self.user_data),
            user_data: self.user_data.to_string_lossy().into_owned(),
            sidecar_path: sidecar::path(),
            can_install_sidecar: sidecar::in_app_image(),
            sidecar_outdated: sidecar::installed_is_outdated(),
        }
    }
}

/// What Settings shows about the integration.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpStatus {
    pub listening: bool,
    /// Why the socket could not be served (the integration stays on but
    /// takes no requests until it is turned off and on again).
    pub error: Option<String>,
    /// Connected sidecars.
    pub clients: usize,
    /// The socket's path (Unix) or the pipe's name (Windows).
    pub endpoint: String,
    pub user_data: String,
    /// The sidecar a client starts (absolute), if found: in an AppImage the
    /// copy [`install_from_app_image`] made.
    pub sidecar_path: Option<String>,
    /// The app runs from an AppImage, whose sidecar must be installed first.
    pub can_install_sidecar: bool,
    /// The installed copy differs from this app's sidecar (an older app
    /// installed it), so installing again updates it.
    pub sidecar_outdated: bool,
}

/// Whether the interface shows its window for `request`: a write waits there
/// for the user's approval unless the stored config has auto-approve on. A
/// read error counts as off, so the window is shown. It reads the config, so
/// it may wait for a settings change under way.
pub fn shows_window(request: &Forwarded, config: &AppConfigStore) -> bool {
    request.kind == ToolKind::Write && !auto_approves(config)
}

/// Whether the stored config has auto-approve on.
fn auto_approves(store: &AppConfigStore) -> bool {
    match store.get("mcpAutoApprove") {
        Ok(stored) => matches!(stored, Some(ConfigValue::Bool(true))),
        Err(err) => {
            log::error!("[mcp] failed to read mcpAutoApprove: {err}");
            false
        }
    }
}
