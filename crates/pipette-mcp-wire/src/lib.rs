// SPDX-License-Identifier: GPL-2.0-or-later
//! The wire format between the MCP sidecar (crates/pipette-mcp) and the
//! app's bridge (crates/pipette-services/src/mcp/): one JSON object per line each way. A
//! client sends `{id, token, tool, args}`; the bridge answers
//! `{id, ok: true, result}` or `{id, ok: false, error: {code, message}}`,
//! with the client's `id` as it came (null when the line was not a
//! request). A client that gives up on a request before its reply sends
//! `{cancel: id, token}`; the bridge ends that request as if its client
//! had gone, and answers nothing.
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

/// Whether a tool only reads, changes a store without asking, or changes
/// the keyboard or its settings after the user's approval in the window (the
/// app's auto-approve setting gives it without asking). `export_keymap` is a
/// write too: the user answers its save dialog.
/// Saves and writes run one at a time; only a write shows the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolKind {
    Read,
    Save,
    Write,
}

impl ToolKind {
    /// How long a request may wait for the user interface's answer; a write includes
    /// the user's approval when it is asked. The app gives up on a write sooner
    /// (`DEADLINE` in pipette-mcp-tools' `src/write/run.rs`), so it does not
    /// start one after the bridge has answered.
    pub fn timeout(self) -> Duration {
        match self {
            Self::Read => Duration::from_secs(30),
            Self::Save | Self::Write => Duration::from_secs(5 * 60),
        }
    }

    /// Whether requests of this kind run one at a time.
    pub fn is_serialized(self) -> bool {
        self != Self::Read
    }
}

/// The backups MCP writes save, one directory per keyboard (pipette-services'
/// `src/mcp/backups.rs`; the keyboard resets of pipette-sync remove them).
pub fn backups_dir(user_data: &Path) -> PathBuf {
    mcp_dir(user_data).join("backups")
}

/// Held while the backups are saved, rotated or removed, so a reset never
/// races a save.
pub static BACKUPS_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Removes the backups of `uid`, or of every keyboard, under
/// [`BACKUPS_LOCK`]. A missing directory is no error.
pub fn remove_backups(user_data: &Path, uid: Option<&str>) -> std::io::Result<()> {
    let _lock = BACKUPS_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = match uid {
        Some(uid) => backups_dir(user_data).join(uid),
        None => backups_dir(user_data),
    };
    match std::fs::remove_dir_all(dir) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// The tools the app answers (pipette-mcp-tools), with
/// their kinds. The bridge refuses a tool missing here without reaching the
/// app, and the sidecar declares exactly these.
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
    ("save_snapshot", ToolKind::Save),
    ("restore_snapshot", ToolKind::Write),
    ("set_layer_name", ToolKind::Write),
    ("set_finger_assignment", ToolKind::Write),
    ("set_combo", ToolKind::Write),
    ("set_tap_dance", ToolKind::Write),
    ("set_key_override", ToolKind::Write),
    ("set_alt_repeat_key", ToolKind::Write),
    ("set_macro", ToolKind::Write),
    ("set_qmk_setting", ToolKind::Write),
    ("set_lighting", ToolKind::Write),
    ("set_encoder", ToolKind::Write),
    ("set_layout_options", ToolKind::Write),
    ("save_practice_text", ToolKind::Save),
    // The native save dialog asks the user; a write so the window shows.
    ("export_keymap", ToolKind::Write),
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

/// A cancel line: the client no longer waits for request `cancel`. An id
/// with no request in flight is ignored.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct ClientCancel {
    pub cancel: Value,
    pub token: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorCode {
    /// The line was not a request.
    BadRequest,
    /// The token did not match the one in `<userData>/mcp/token`.
    Unauthorized,
    UnknownTool,
    /// The user interface is not taking requests yet (or no longer).
    NotReady,
    Timeout,
    /// The bridge was stopped while the request waited.
    Stopped,
    /// The user interface's handler failed; the message is its error.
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
    fn a_cancel_line_reads_back_and_is_not_a_request() {
        let cancel = ClientCancel { cancel: serde_json::json!(7), token: "t".to_owned() };
        let line = serde_json::to_string(&cancel).expect("a line");
        assert_eq!(line, r#"{"cancel":7,"token":"t"}"#);
        assert_eq!(serde_json::from_str::<ClientCancel>(&line).expect("a cancel"), cancel);
        assert!(serde_json::from_str::<ClientRequest>(&line).is_err());
        let request = r#"{"id":7,"token":"t","tool":"ping"}"#;
        assert!(serde_json::from_str::<ClientCancel>(request).is_err());
    }

    #[test]
    fn the_pipe_name_is_the_fnv1a_of_the_path() {
        // FNV-1a 64 of the empty input is its offset basis.
        assert_eq!(pipe_name(Path::new("")), r"\\.\pipe\pipette-mcp-cbf29ce484222325");
    }
}
