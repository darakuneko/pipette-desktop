// SPDX-License-Identifier: GPL-2.0-or-later
//! The events the backend sends to the pages, named by the `IpcChannels`
//! strings (src/shared/ipc/channels.ts) the shim's `subscribe`
//! (src/tauri-shim/ipc.ts) listens on. The services' events
//! (`pipette_services::events`) reach the pages through [`sink`].

use std::sync::Arc;

use pipette_services::events::{Event, EventSink};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Runtime};

#[cfg(test)]
pub use pipette_services::events::I18N_PACK_CHANGED;
pub use pipette_services::events::THEME_PACK_CHANGED;

/// Sends `payload` on `event` to every page. A failure is logged.
pub fn emit_all<R: Runtime, S: Serialize + Clone>(app: &AppHandle<R>, event: &str, payload: S) {
    if let Err(err) = app.emit(event, payload) {
        log::error!("failed to emit {event}: {err}");
    }
}

/// The services' events, sent to every page on their channels.
struct PageEvents<R: Runtime>(AppHandle<R>);

impl<R: Runtime> EventSink for PageEvents<R> {
    fn emit(&self, event: Event) {
        emit_all(&self.0, event.name(), event.payload());
    }
}

/// The sink of `app`'s pages.
pub fn sink<R: Runtime>(app: &AppHandle<R>) -> Arc<dyn EventSink> {
    Arc::new(PageEvents(app.clone()))
}

#[cfg(test)]
mod tests {
    use pipette_services::events::{
        SYNC_FORMAT_STATUS_CHANGED, SYNC_PENDING_STATUS, SYNC_PROGRESS, SYNC_UNIT_APPLIED,
    };

    use super::*;

    #[test]
    fn the_events_have_the_names_of_their_ipc_channels() {
        let channels = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/shared/ipc/channels.ts"),
        )
        .unwrap();
        for (key, event) in [
            ("SYNC_PENDING_STATUS", SYNC_PENDING_STATUS),
            ("SYNC_FORMAT_STATUS_CHANGED", SYNC_FORMAT_STATUS_CHANGED),
            ("SYNC_PROGRESS", SYNC_PROGRESS),
            ("SYNC_UNIT_APPLIED", SYNC_UNIT_APPLIED),
            ("I18N_PACK_CHANGED", I18N_PACK_CHANGED),
            ("THEME_PACK_CHANGED", THEME_PACK_CHANGED),
            ("UPDATE_PROGRESS", crate::updater::UPDATE_PROGRESS),
            ("MCP_REQUEST", crate::mcp_bridge::MCP_REQUEST),
            ("MCP_CANCEL", crate::mcp_bridge::MCP_CANCEL),
        ] {
            let line = format!("  {key}: '{event}',");
            assert!(channels.lines().any(|l| l == line), "channels.ts has no line {line:?}");
        }
    }
}
