// SPDX-License-Identifier: GPL-2.0-or-later
// The MCP bridge (src-tauri/src/mcp_bridge/mod.rs).

/** A request the bridge hands to the page (the `mcp:request` event). `id`
 *  is the bridge's own; the answer goes back with `mcpRespond(id, …)`. */
export interface McpRequest {
  id: number
  tool: string
  args: unknown
}

/** The page's answer: `error` when the tool failed, otherwise `result`. */
export type McpResponse = { result: unknown } | { error: string }

/** What Settings shows about the integration. `endpoint` is the socket's
 *  path (Linux, macOS) or the named pipe's name (Windows). */
export interface McpStatus {
  listening: boolean
  /** Why the socket could not be served; null while it works or starts. */
  error: string | null
  clients: number
  endpoint: string
  userData: string
  /** The sidecar a client starts, if found; in an AppImage, the copy
   *  `mcpInstallSidecar` made. */
  sidecarPath: string | null
  /** The app runs from an AppImage: its sidecar is installed to
   *  ~/.local/bin before a client can start it. */
  canInstallSidecar: boolean
  /** The installed copy differs from this app's sidecar (an older app
   *  installed it): installing again updates it. */
  sidecarOutdated: boolean
}

/** The answer of `mcpInstallSidecar`. */
export interface McpInstallResult {
  success: boolean
  path: string | null
  error: string | null
}

/** A backup an MCP write saved (src-tauri/src/mcp_bridge/backups.rs). */
export interface McpBackupMeta {
  /** The save time in ms as digits; ids sort by age. */
  id: string
  label: string
  savedAt: number
}

/** The answer of the mcpBackup* members: `entry` from a save, `entries`
 *  (newest first) from a list, `data` from a load. */
export interface McpBackupResult {
  success: boolean
  entry?: McpBackupMeta
  entries?: McpBackupMeta[]
  data?: string
  error?: string
}
