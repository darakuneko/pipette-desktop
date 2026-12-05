// SPDX-License-Identifier: GPL-2.0-or-later
// The tools the page answers for the MCP bridge, by name. The bridge
// (src-tauri/src/mcp_bridge/protocol.rs) keeps the same names with each
// tool's kind, read or write, and refuses a name it does not list.

import type { McpResponse } from '../../shared/types/mcp'

export type McpToolHandler = (args: unknown) => unknown

export type McpToolRegistry = Readonly<Record<string, McpToolHandler>>

export const MCP_TOOLS: McpToolRegistry = {
  ping: () => ({ pong: true, appVersion: __APP_VERSION__ }),
}

/** Runs `tool` with `args`: its result, or its failure as an error. */
export async function runMcpTool(
  tool: string,
  args: unknown,
  tools: McpToolRegistry = MCP_TOOLS,
): Promise<McpResponse> {
  const handler = Object.hasOwn(tools, tool) ? tools[tool] : undefined
  if (!handler) return { error: `unknown tool ${tool}` }
  try {
    return { result: (await handler(args)) ?? null }
  } catch (err) {
    return { error: err instanceof Error ? err.message : String(err) }
  }
}
