// SPDX-License-Identifier: GPL-2.0-or-later
// Brings the main window up when an MCP request needs the user: an
// approval, the keyboard unlock or a save dialog. The bridge leaves the
// window alone for a write while auto-approve is on
// (src-tauri/src/mcp_bridge/mod.rs), so the page asks for it here.

/** A failure is logged: the request goes on and waits for the user. */
export async function showMcpWindow(): Promise<void> {
  try {
    await window.vialAPI.windowShow()
  } catch (err) {
    console.error('[mcp] failed to show the window:', err)
  }
}
