// SPDX-License-Identifier: GPL-2.0-or-later
//! The app's side of the MCP integration: while `AppConfig.mcpEnabled` is
//! on, a local socket (server.rs) takes requests from the MCP sidecar and
//! hands each to the page as the `mcp:request` event; the page
//! (src/renderer/mcp/use-mcp-bridge-host.ts) runs the tool and answers with
//! `mcp_respond`. The page calls `mcp_ready` once it listens; until then,
//! and while it loads again, requests are answered "not ready". A write
//! request shows and focuses the main window, where the user approves it,
//! unless `AppConfig.mcpAutoApprove` is on; the page then shows the window
//! only for what still needs the user
//! (src/renderer/mcp/show-window.ts).
//!
//! The commands are behind the shim's mcp members
//! (src/tauri-shim/api/mcp.ts).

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
use tauri::{AppHandle, Manager, Runtime, State};
use tokio::sync::watch;

use self::hub::{Forwarded, Hub};
use self::protocol::{BridgeError, ErrorCode, ToolKind};
use crate::app_config::AppConfig;

/// `IpcChannels.MCP_REQUEST`: a request for the page (`{ id, tool, args }`).
pub const MCP_REQUEST: &str = "mcp:request";

/// `IpcChannels.MCP_CANCEL`: a request the page must stop working on
/// (`{ id }`): the bridge answered it without the page.
pub const MCP_CANCEL: &str = "mcp:cancel";

/// The bridge of this app: the requests in flight and the socket, when
/// enabled.
pub struct McpBridge {
    hub: Arc<Hub>,
    user_data: PathBuf,
    state: Mutex<BridgeState>,
}

#[derive(Default)]
struct BridgeState {
    running: Option<Running>,
    /// The last listener's task, which the next one waits for before it
    /// binds, so an old task never meets the new socket or pipe.
    previous: Option<tauri::async_runtime::JoinHandle<()>>,
}

/// The socket being served; dropping `stop` (or sending true) ends it.
struct Running {
    stop: watch::Sender<bool>,
    listening: Arc<AtomicBool>,
    /// Why the socket could not be served, once it failed.
    error: Arc<Mutex<Option<String>>>,
}

impl McpBridge {
    fn new(
        user_data: &Path,
        forward: impl Fn(&Forwarded) + Send + Sync + 'static,
        cancel: impl Fn(u64) + Send + Sync + 'static,
    ) -> Self {
        Self {
            hub: Arc::new(Hub::with_cancel(forward, cancel)),
            user_data: user_data.to_path_buf(),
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
        state.previous = Some(tauri::async_runtime::spawn(async move {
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
    /// copy `mcp_install_sidecar` made.
    pub sidecar_path: Option<String>,
    /// The app runs from an AppImage, whose sidecar must be installed first.
    pub can_install_sidecar: bool,
    /// The installed copy differs from this app's sidecar (an older app
    /// installed it), so installing again updates it.
    pub sidecar_outdated: bool,
}

/// Whether the stored config has auto-approve on. A read error counts as
/// off, so the window is shown.
fn auto_approves(store: &AppConfigStore) -> bool {
    match store.get("mcpAutoApprove") {
        Ok(stored) => matches!(stored, Some(ConfigValue::Bool(true))),
        Err(err) => {
            log::error!("[mcp] failed to read mcpAutoApprove: {err}");
            false
        }
    }
}

/// Manages the bridge, which forwards each request to the pages as
/// `mcp:request` and, for a write without auto-approve, shows and focuses the
/// main window.
///
/// The hub calls the forward under its pending lock, which the main thread
/// takes too (`on_page_load`, `set_enabled`), while showing the window (and
/// emitting, with some runtime features) waits for the main thread. So the
/// forward only queues the work there without waiting, and the queued work
/// drops a request that ended in the meantime (closed, reloaded, timed out).
/// The config is read in that queued work too: a settings change holds the
/// config's lock while it turns the bridge off, which takes the pending lock.
pub fn manage<R: Runtime>(app: &AppHandle<R>, user_data: &Path) {
    let handle = app.clone();
    let cancel_handle = app.clone();
    let cancel = move |id: u64| {
        let app = cancel_handle.clone();
        let queued = cancel_handle.run_on_main_thread(move || {
            crate::events::emit_all(&app, MCP_CANCEL, serde_json::json!({ "id": id }));
        });
        if let Err(err) = queued {
            log::error!("[mcp] failed to hand a cancel to the main thread: {err}");
        }
    };
    app.manage(McpBridge::new(
        user_data,
        move |request| {
            let (app, request) = (handle.clone(), request.clone());
            let queued = handle.run_on_main_thread(move || {
                let Some(bridge) = app.try_state::<McpBridge>() else { return };
                // Read before the check below: it may wait for the config's
                // lock while a settings change ends the request.
                let shows_window = request.kind == ToolKind::Write
                    && !app.try_state::<AppConfig>().is_some_and(|config| auto_approves(&config));
                if !bridge.hub.is_waiting(request.id) {
                    return;
                }
                if shows_window && let Some(window) = crate::main_window::main_window(&app) {
                    crate::main_window::reveal(&window);
                }
                crate::events::emit_all(&app, MCP_REQUEST, request);
            });
            if let Err(err) = queued {
                log::error!("[mcp] failed to hand a request to the main thread: {err}");
            }
        },
        cancel,
    ));
}

/// [`McpBridge::set_enabled`] on the managed bridge, if any.
pub fn set_enabled<R: Runtime>(app: &AppHandle<R>, enabled: bool) {
    if let Some(bridge) = app.try_state::<McpBridge>() {
        bridge.set_enabled(enabled);
    }
}

/// The main window started loading a page: the old page's subscription is
/// gone until the new one calls `mcp_ready`.
pub fn on_page_load<R: Runtime>(app: &AppHandle<R>) {
    if let Some(bridge) = app.try_state::<McpBridge>() {
        bridge.hub.set_ready(false);
    }
}

/// The page's answer to request `id`: `error` when its handler failed,
/// otherwise `result`. An answer nobody waits for (timed out) is dropped.
#[tauri::command]
pub fn mcp_respond(bridge: State<'_, McpBridge>, id: u64, result: Option<Value>, error: Option<String>) {
    let outcome = match error {
        Some(message) => Err(BridgeError::new(ErrorCode::ToolFailed, message)),
        None => Ok(result.unwrap_or(Value::Null)),
    };
    if !bridge.hub.respond(id, outcome) {
        log::debug!("[mcp] an answer to request {id} came after it ended");
    }
}

/// The page listens to `mcp:request`.
#[tauri::command]
pub fn mcp_ready(bridge: State<'_, McpBridge>) {
    bridge.hub.set_ready(true);
}

#[tauri::command]
pub fn mcp_status(bridge: State<'_, McpBridge>) -> McpStatus {
    bridge.status()
}

/// Copies the AppImage's sidecar to `~/.local/bin/pipette-mcp`.
#[tauri::command]
pub fn mcp_install_sidecar() -> sidecar::McpInstallResult {
    sidecar::install_from_app_image()
}
