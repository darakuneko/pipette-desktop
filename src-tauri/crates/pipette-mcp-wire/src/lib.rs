// SPDX-License-Identifier: GPL-2.0-or-later
//! The wire format between the MCP sidecar (crates/pipette-mcp) and the
//! app's bridge (src/mcp_bridge/): one JSON object per line each way. A
//! client sends `{id, token, tool, args}`; the bridge answers
//! `{id, ok: true, result}` or `{id, ok: false, error: {code, message}}`,
//! with the client's `id` as it came (null when the line was not a
//! request).
//!
//! Both sides find the socket (Unix), the named pipe (Windows) and the
//! token from the same userData directory.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub fn mcp_dir(user_data: &Path) -> PathBuf {
    user_data.join("mcp")
}

/// The token a client sends with each request; the bridge writes a new one
/// each time it starts.
pub fn token_path(user_data: &Path) -> PathBuf {
    mcp_dir(user_data).join("token")
}

pub fn socket_path(user_data: &Path) -> PathBuf {
    mcp_dir(user_data).join("pipette.sock")
}

/// `\\.\pipe\pipette-mcp-<hash>`, the hash being the 64-bit FNV-1a of the
/// userData path's UTF-8 bytes in 16 lowercase hex digits: one pipe per
/// userData directory, as there is one socket per directory on Unix.
pub fn pipe_name(user_data: &Path) -> String {
    let hash = user_data
        .to_string_lossy()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3));
    format!(r"\\.\pipe\pipette-mcp-{hash:016x}")
}

/// Where a client connects: the socket's path (Unix) or the pipe's name
/// (Windows).
pub fn endpoint(user_data: &Path) -> String {
    if cfg!(windows) { pipe_name(user_data) } else { socket_path(user_data).to_string_lossy().into_owned() }
}

/// Whether a tool only reads or may change the keyboard or the stores.
/// Writes wait for the user's approval in the window, one at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolKind {
    Read,
    Write,
}

impl ToolKind {
    /// How long a request may wait for the page's answer; a write includes
    /// the user's approval.
    pub fn timeout(self) -> Duration {
        match self {
            Self::Read => Duration::from_secs(30),
            Self::Write => Duration::from_secs(5 * 60),
        }
    }
}

/// The tools the page answers (src/renderer/mcp/mcp-tool-registry.ts), with
/// their kinds. The bridge refuses a tool missing here without reaching the
/// page, and the sidecar declares exactly these.
pub const TOOLS: &[(&str, ToolKind)] = &[
    ("ping", ToolKind::Read),
    ("list_keyboards", ToolKind::Read),
    ("get_status", ToolKind::Read),
    ("get_keymap", ToolKind::Read),
    ("get_dynamic_entries", ToolKind::Read),
    ("get_macros", ToolKind::Read),
    ("get_qmk_settings", ToolKind::Read),
    ("get_lighting", ToolKind::Read),
    ("get_encoders", ToolKind::Read),
    ("get_layout_options", ToolKind::Read),
    ("get_typing_summary", ToolKind::Read),
    ("get_wpm_trend", ToolKind::Read),
    ("get_key_heatmap", ToolKind::Read),
    ("get_bigram_stats", ToolKind::Read),
    ("get_ergonomics", ToolKind::Read),
    ("get_layer_usage", ToolKind::Read),
    ("get_tapping_term_analysis", ToolKind::Read),
    ("get_rollover", ToolKind::Read),
    ("get_typing_profile", ToolKind::Read),
    ("get_weekly_report", ToolKind::Read),
    ("get_streak_goal", ToolKind::Read),
    ("compare_layouts", ToolKind::Read),
    ("list_snapshots", ToolKind::Read),
    ("diff_snapshot", ToolKind::Read),
    ("list_backups", ToolKind::Read),
    ("set_keys", ToolKind::Write),
    ("save_snapshot", ToolKind::Write),
    ("restore_snapshot", ToolKind::Write),
    ("set_layer_name", ToolKind::Write),
    ("set_finger_assignment", ToolKind::Write),
];

pub fn tool_kind(tool: &str) -> Option<ToolKind> {
    TOOLS.iter().find(|(name, _)| *name == tool).map(|(_, kind)| *kind)
}

/// A request line.
#[derive(Debug, Serialize, Deserialize)]
pub struct ClientRequest {
    #[serde(default)]
    pub id: Value,
    pub token: String,
    pub tool: String,
    #[serde(default)]
    pub args: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorCode {
    /// The line was not a request.
    BadRequest,
    /// The token did not match the one in `<userData>/mcp/token`.
    Unauthorized,
    UnknownTool,
    /// The page has not subscribed yet (or is reloading).
    NotReady,
    Timeout,
    /// The bridge was stopped while the request waited.
    Stopped,
    /// The page's handler failed; the message is its error.
    ToolFailed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BridgeError {
    pub code: ErrorCode,
    pub message: String,
}

impl BridgeError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }
}

/// What a request ends with.
pub type Outcome = Result<Value, BridgeError>;

/// The line the bridge answers with, before its newline.
pub fn reply_line(id: &Value, outcome: &Outcome) -> String {
    let reply = match outcome {
        Ok(result) => serde_json::json!({ "id": id, "ok": true, "result": result }),
        Err(error) => serde_json::json!({ "id": id, "ok": false, "error": error }),
    };
    reply.to_string()
}

/// A reply line as a client reads it.
#[derive(Debug, Deserialize)]
pub struct Reply {
    #[serde(default)]
    pub id: Value,
    pub ok: bool,
    #[serde(default)]
    pub result: Value,
    pub error: Option<BridgeError>,
}

impl Reply {
    pub fn into_outcome(self) -> Outcome {
        match (self.ok, self.error) {
            (true, _) => Ok(self.result),
            (false, Some(error)) => Err(error),
            (false, None) => {
                Err(BridgeError::new(ErrorCode::ToolFailed, "the bridge failed without a reason"))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_line_reads_back_as_its_outcome() {
        let id = serde_json::json!(3);
        for outcome in
            [Ok(serde_json::json!({ "pong": true })), Err(BridgeError::new(ErrorCode::NotReady, "wait"))]
        {
            let reply: Reply = serde_json::from_str(&reply_line(&id, &outcome)).expect("a reply");
            assert_eq!(reply.id, id);
            assert_eq!(reply.into_outcome(), outcome);
        }
    }

    #[test]
    fn the_pipe_name_is_the_fnv1a_of_the_path() {
        // FNV-1a 64 of the empty input is its offset basis.
        assert_eq!(pipe_name(Path::new("")), r"\\.\pipe\pipette-mcp-cbf29ce484222325");
    }
}
