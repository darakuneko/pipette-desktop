// SPDX-License-Identifier: GPL-2.0-or-later
//! What the Tools tab shows and writes (SettingsToolsTab.tsx,
//! McpSettings.tsx, McpClientConfig.tsx): the settings read from the app's
//! config and what a change of each writes.

use pipette_app_config::{DEFAULTS, Object, Value, clamp_zoom_factor};
use pipette_js_json::stringify_with_gap;

/// The idle minutes offered before the keyboard locks.
pub const AUTO_LOCK_MINUTES: [u32; 6] = [10, 20, 30, 40, 50, 60];
/// The lengths offered for the keymap history.
pub const HISTORY_SIZES: [u32; 6] = [10, 25, 50, 100, 200, 500];

/// What the app offers of the settings the shipped app has. What it lacks is
/// shown and cannot be changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Features {
    /// The MCP integration.
    pub mcp: bool,
    /// The windows of the language packs, key labels and theme packs.
    pub pack_windows: bool,
    /// Looking for a newer version.
    pub update_check: bool,
}

/// The config values the tab shows.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolsConfig {
    pub zoom_factor: f64,
    pub auto_launch: bool,
    pub tray_resident: bool,
    pub restore_last_session: bool,
    pub start_in_tray: bool,
    pub mcp_enabled: bool,
    pub mcp_auto_approve: bool,
    pub debug_mode: bool,
    pub basic_view_type: String,
    pub default_layout: String,
    pub auto_advance: bool,
    pub split_keys: bool,
    pub quick_select: bool,
    pub layer_panel_open: bool,
    pub max_keymap_history: u32,
    pub auto_lock_minutes: u32,
}

impl ToolsConfig {
    /// The settings of `config`, with the app's default for what it lacks.
    pub fn read(config: &Object) -> Self {
        Self::read_with(|key| config.get(key))
    }

    /// The settings of the values `stored` gives, with the app's default for
    /// what it lacks.
    pub fn read_with<'a>(stored: impl Fn(&str) -> Option<&'a Value>) -> Self {
        let value = |key: &str| stored(key).or_else(|| DEFAULTS.values.get(key));
        let flag = |key: &str| value(key).is_some_and(Value::is_truthy);
        let text = |key: &str, fallback: &str| {
            value(key).and_then(Value::as_str).filter(|v| !v.is_empty()).unwrap_or(fallback).to_owned()
        };
        let number = |key: &str, fallback: f64| match value(key) {
            Some(Value::Number(n)) if n.is_finite() => *n,
            _ => fallback,
        };
        Self {
            zoom_factor: number("zoomFactor", DEFAULTS.zoom_default),
            auto_launch: flag("autoLaunch"),
            tray_resident: flag("trayResident"),
            restore_last_session: flag("restoreLastSession"),
            start_in_tray: flag("startInTray"),
            mcp_enabled: flag("mcpEnabled"),
            // Approving every change takes the stored `true` alone.
            mcp_auto_approve: value("mcpAutoApprove") == Some(&Value::Bool(true)),
            debug_mode: flag("debugMode"),
            basic_view_type: text("defaultBasicViewType", "ansi"),
            default_layout: text("defaultKeyboardLayout", "qwerty"),
            auto_advance: flag("defaultAutoAdvance"),
            split_keys: text("defaultSplitKeyMode", "split") == "split",
            quick_select: flag("defaultQuickSelect"),
            layer_panel_open: flag("defaultLayerPanelOpen"),
            max_keymap_history: number("maxKeymapHistory", 100.) as u32,
            auto_lock_minutes: number("autoLockTime", 10.) as u32,
        }
    }
}

/// One value to write to the app's config.
pub type Write = (&'static str, Value);

/// What the tray residency switch writes. Turning it off also turns starting
/// in the tray off: a hidden window with no tray icon could not be reopened.
pub fn toggle_tray_resident(config: &ToolsConfig) -> Vec<Write> {
    let next = !config.tray_resident;
    let mut writes = vec![("trayResident", Value::Bool(next))];
    if !next && config.start_in_tray {
        writes.push(("startInTray", Value::Bool(false)));
    }
    writes
}

/// The zoom the text of the field stands for, within the range. A number
/// field gives no text for what it cannot read, and no text counts as 0.
pub fn read_zoom(text: &str, _current: i64) -> i64 {
    let number = text.trim().parse().ok().filter(|n: &f64| !n.is_nan()).unwrap_or(0.);
    clamp_zoom_factor(Some(&Value::Number(number))) as i64
}

/// A saved default layout whose Key Label is gone is set back to QWERTY, once
/// the installed labels are known.
pub fn heal_layout(default_layout: &str, options: &[(String, String)], labels_known: bool) -> Option<Write> {
    let known = options.iter().any(|(id, _)| id == default_layout);
    (labels_known && !default_layout.is_empty() && !known)
        .then(|| ("defaultKeyboardLayout", Value::from("qwerty")))
}

/// The state of the MCP bridge.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct McpStatus {
    pub listening: bool,
    /// Why the socket could not be served.
    pub error: Option<String>,
    pub clients: u32,
    pub endpoint: String,
    pub user_data: String,
    /// The command a client starts, if found.
    pub sidecar_path: Option<String>,
    /// The command has to be installed before a client can start it.
    pub can_install_sidecar: bool,
    /// The installed command is an older one.
    pub sidecar_outdated: bool,
}

/// The installing of the MCP command.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum McpInstall {
    #[default]
    Idle,
    Installing,
    Installed(String),
    Failed(String),
}

/// The configuration to paste into an MCP client, once there is a command to
/// start.
pub fn client_config(status: &McpStatus, install: &McpInstall) -> Option<String> {
    let path = match install {
        McpInstall::Installed(path) => Some(path),
        _ => status.sidecar_path.as_ref(),
    }?;
    let object = |fields: Vec<(&str, Value)>| {
        let mut object = Object::default();
        for (key, value) in fields {
            object.insert(key, value);
        }
        Value::Object(object)
    };
    let args = Value::Array(vec!["--user-data".into(), status.user_data.as_str().into()]);
    let server = object(vec![("command", path.as_str().into()), ("args", args)]);
    let config = object(vec![("mcpServers", object(vec![("pipette", server)]))]);
    Some(stringify_with_gap(&config, "  "))
}
