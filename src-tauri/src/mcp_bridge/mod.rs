// SPDX-License-Identifier: GPL-2.0-or-later
//! The page's side of the MCP bridge (`pipette_services::mcp`): each request
//! reaches the page as the `mcp:request` event; the page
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

use std::path::Path;
use std::sync::Arc;

pub use pipette_services::mcp::McpBridge;
use pipette_services::mcp::{Forwarded, McpInstallResult, McpStatus, McpUi, ToolKind, shows_window};
use serde_json::Value;
use tauri::{AppHandle, Manager, Runtime, State};

use crate::app_config::AppConfig;

/// `IpcChannels.MCP_REQUEST`: a request for the page (`{ id, tool, args }`).
pub const MCP_REQUEST: &str = "mcp:request";

/// `IpcChannels.MCP_CANCEL`: a request the page must stop working on
/// (`{ id }`): the bridge answered it without the page.
pub const MCP_CANCEL: &str = "mcp:cancel";

/// The pages of the app as the bridge's user interface.
///
/// The bridge calls the forward under its pending lock, which the main
/// thread takes too (`on_page_load`, `set_enabled`), while showing the window
/// (and emitting, with some runtime features) waits for the main thread. So
/// the forward only queues the work there without waiting, and the queued
/// work drops a request that ended in the meantime (closed, reloaded, timed
/// out). The config is read in that queued work too: a settings change holds
/// the config's lock while it turns the bridge off, which takes the pending
/// lock.
struct Pages<R: Runtime>(AppHandle<R>);

impl<R: Runtime> McpUi for Pages<R> {
    fn forward(&self, request: &Forwarded) {
        let (app, request) = (self.0.clone(), request.clone());
        let queued = self.0.run_on_main_thread(move || {
            let Some(bridge) = app.try_state::<McpBridge>() else { return };
            // Read before the check below: it may wait for the config's
            // lock while a settings change ends the request.
            let shows_window = app
                .try_state::<AppConfig>()
                .map_or(request.kind == ToolKind::Write, |config| shows_window(&request, &config));
            if !bridge.is_waiting(request.id) {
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
    }

    fn cancel(&self, id: u64) {
        let app = self.0.clone();
        let queued = self.0.run_on_main_thread(move || {
            crate::events::emit_all(&app, MCP_CANCEL, serde_json::json!({ "id": id }));
        });
        if let Err(err) = queued {
            log::error!("[mcp] failed to hand a cancel to the main thread: {err}");
        }
    }
}

/// Manages the bridge of `user_data`, which forwards to the pages.
pub fn manage<R: Runtime>(app: &AppHandle<R>, user_data: &Path) {
    let runtime = tauri::async_runtime::handle().inner().clone();
    app.manage(McpBridge::new(user_data, runtime, Arc::new(Pages(app.clone()))));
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
        bridge.set_ready(false);
    }
}

/// The page's answer to request `id`: `error` when its handler failed,
/// otherwise `result`.
#[tauri::command]
pub fn mcp_respond(bridge: State<'_, McpBridge>, id: u64, result: Option<Value>, error: Option<String>) {
    bridge.respond(id, result, error);
}

/// The page listens to `mcp:request`.
#[tauri::command]
pub fn mcp_ready(bridge: State<'_, McpBridge>) {
    bridge.set_ready(true);
}

#[tauri::command]
pub fn mcp_status(bridge: State<'_, McpBridge>) -> McpStatus {
    bridge.status()
}

/// Copies the AppImage's sidecar to `~/.local/bin/pipette-mcp`.
#[tauri::command]
pub fn mcp_install_sidecar() -> McpInstallResult {
    pipette_services::mcp::install_from_app_image()
}
