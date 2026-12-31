// SPDX-License-Identifier: GPL-2.0-or-later
//! The tools the app answers for the MCP bridge (`src/renderer/mcp/`), by the
//! names the sidecar declares (`pipette_mcp_wire::TOOLS`): their arguments,
//! checks, answers and error texts.
//!
//! The reads take the connected keyboard from the session's snapshot, and the
//! analytics, snapshots and backups from the services. A write states what it
//! would change ([`ApprovalRequest`]) and asks the application for the
//! approval ([`AppPort`]); once approved it looks at the keyboard again,
//! unlocks it when needed, saves a backup and writes through the session.
//! Writes run one at a time, and each only on the keyboard that was open when
//! it was asked for.

mod analytics;
mod args;
mod device;
mod effects;
#[cfg(test)]
mod goldens;
mod json;
mod keycodes;
mod ports;
mod shown;
mod snapshots;
mod write;

use std::sync::Arc;

use pipette_keyboard_stores::read_pipette_settings;
use pipette_services::Services;
use pipette_session::SessionHandle;
use pipette_stats::LocalZone;
use pipette_typing_analytics_db::TypingAnalyticsDb;
use serde_json::{Value, json};

pub use ports::{
    Answer, AppPort, ApprovalRequest, Cancel, Caution, Changed, Export, ExportFormat, Exported, KeyChange,
    Outcome, Section, SectionTitle, ValueChange,
};

/// A tool's answer, or why it failed.
pub(crate) type Result<T> = std::result::Result<T, String>;

/// What the tools work on.
pub struct McpToolsDeps {
    pub session: SessionHandle,
    pub services: Arc<Services>,
    pub app: Arc<dyn AppPort>,
    /// The local time of the analytics' days.
    pub zone: LocalZone,
    /// The wall clock, in milliseconds since the epoch.
    pub now_ms: Arc<dyn Fn() -> f64 + Send + Sync>,
    pub app_version: String,
}

pub struct McpTools {
    session: SessionHandle,
    services: Arc<Services>,
    app: Arc<dyn AppPort>,
    zone: LocalZone,
    now_ms: Arc<dyn Fn() -> f64 + Send + Sync>,
    app_version: String,
    /// Held by the write that runs, in the order the writes came.
    writes: tokio::sync::Mutex<()>,
}

impl McpTools {
    pub fn new(deps: McpToolsDeps) -> Self {
        let McpToolsDeps { session, services, app, zone, now_ms, app_version } = deps;
        Self { session, services, app, zone, now_ms, app_version, writes: Default::default() }
    }

    /// Runs `tool` with `args`. To be polled inside the services' runtime.
    /// Cancelling `cancel` ends a wait for the user; a write that has
    /// started runs to its end.
    pub async fn run(&self, tool: &str, args: &Value, cancel: Cancel) -> std::result::Result<Value, String> {
        match tool {
            "ping" => Ok(json!({ "pong": true, "appVersion": self.app_version })),
            "list_keyboards" => self.list_keyboards().await,
            "get_status" => {
                Ok(device::status(self.shown().as_ref().map(|s| (&*s.keyboard, s.device_name.as_str()))))
            }
            "get_keymap" => self.read(args, device::keymap),
            "get_dynamic_entries" => self.read(args, |_, k| Ok(device::dynamic_entries(k))),
            "get_macros" => self.read(args, |_, k| Ok(device::macros(k))),
            "get_qmk_settings" => self.read(args, |_, k| Ok(device::qmk_settings(k))),
            "get_lighting" => self.read(args, |_, k| Ok(device::lighting(k))),
            "get_encoders" => self.read(args, |_, k| Ok(device::encoders(k))),
            "get_layout_options" => self.read(args, |_, k| Ok(device::layout_options(k))),
            "get_typing_summary" => self.typing_summary(args).await,
            "get_wpm_trend" => self.wpm_trend(args).await,
            "get_key_heatmap" => self.key_heatmap(args).await,
            "get_bigram_stats" => self.bigram_stats(args).await,
            "get_ergonomics" => self.ergonomics(args).await,
            "get_layer_usage" => self.layer_usage(args).await,
            "get_tapping_term_analysis" => self.tapping_term_analysis(args).await,
            "get_rollover" => self.rollover(args).await,
            "get_typing_profile" => self.typing_profile(args).await,
            "get_weekly_report" => self.weekly_report(args).await,
            "get_streak_goal" => self.streak_goal(args).await,
            "compare_layouts" => self.compare_layouts(args).await,
            "list_snapshots" => self.list_snapshots(args),
            "diff_snapshot" => self.diff_snapshot(args),
            "list_backups" => self.list_backups(args).await,
            "save_snapshot" => self.save_snapshot(args),
            "save_practice_text" => self.save_practice_text(args),
            "export_keymap" => self.export_keymap(args, cancel).await,
            "set_keys"
            | "set_layer_name"
            | "set_finger_assignment"
            | "set_combo"
            | "set_tap_dance"
            | "set_key_override"
            | "set_alt_repeat_key"
            | "set_macro"
            | "set_qmk_setting"
            | "set_lighting"
            | "set_encoder"
            | "set_layout_options"
            | "restore_snapshot" => self.write(tool, args, cancel).await,
            _ => Err(format!("unknown tool {tool}")),
        }
    }

    fn shown(&self) -> Option<shown::Shown> {
        shown::shown(self.session.snapshot())
    }

    /// A read of the shown keyboard.
    fn read(
        &self,
        args: &Value,
        read: impl FnOnce(&Value, &pipette_session::Keyboard) -> Result<Value>,
    ) -> Result<Value> {
        read(args, &shown::require(self.shown())?.keyboard)
    }

    fn now(&self) -> f64 {
        (self.now_ms)()
    }

    /// Runs `read` on the analytics database with this device's hash.
    async fn analytics<T: Send + 'static>(
        &self,
        read: impl FnOnce(&TypingAnalyticsDb, &str) -> std::result::Result<T, String> + Send + 'static,
    ) -> Result<T> {
        let ready = self.services.analytics.ready().await.map_err(|e| e.to_string())?;
        let own = ready.machine_hash.clone();
        ready.db.call(move |db| read(db, &own)).await.map_err(|e| e.to_string())?
    }

    /// The settings file of `uid`, as far as it can be read.
    fn settings(&self, uid: &str) -> Result<pipette_js_json::Object> {
        let file = read_pipette_settings(&self.services.stores, uid).map_err(|e| e.to_string())?;
        let settings =
            file.content.as_deref().and_then(pipette_keyboard_data::pipette_settings::parse_pipette_settings);
        Ok(settings.and_then(|s| s.readable().as_object().cloned()).unwrap_or_default())
    }

    /// `uid`, else the shown keyboard's.
    fn uid(&self, args: &args::Args) -> Result<String> {
        if let Some(uid) = args::optional_string(args, "uid")? {
            return Ok(uid);
        }
        self.shown().map(|s| s.uid).ok_or_else(|| {
            "uid is required while no keyboard's keymap is shown in Pipette (see list_keyboards)".into()
        })
    }
}
