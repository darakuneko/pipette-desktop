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
