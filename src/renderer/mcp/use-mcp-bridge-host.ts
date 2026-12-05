// SPDX-License-Identifier: GPL-2.0-or-later
// Answers the MCP bridge's requests (src-tauri/src/mcp_bridge/mod.rs) for
// as long as the app runs, connected to a keyboard or not. useStartupPrompts
// (use-startup-prompts.ts) calls it, and App calls that before its
// disconnected view returns, so connecting does not drop the subscription.
// Every request gets exactly one answer.
// The keyboard App passes in is kept in a ref: the subscription stays
// put while handlers read the latest state.

import { useEffect, useRef } from 'react'
import type { McpRequest } from '../../shared/types/mcp'
import { MCP_TOOLS, runMcpTool, type McpToolRegistry } from './mcp-tool-registry'
import { connectedKeyboard, type McpKeyboardSource, type McpToolContext } from './tools/context'
import { requestMcpApproval } from './approval-store'

export async function answerMcpRequest(
  request: McpRequest,
  context: McpToolContext,
  tools: McpToolRegistry = MCP_TOOLS,
): Promise<void> {
  const response = await runMcpTool(request.tool, request.args, context, tools)
  try {
    await window.vialAPI.mcpRespond(request.id, response)
  } catch (err) {
    // The bridge times the request out on its side.
    console.error('[mcp] failed to answer a request:', err)
  }
}

export function useMcpBridgeHost(source: McpKeyboardSource): void {
  const sourceRef = useRef(source)
  sourceRef.current = source
  useEffect(() => {
    const context: McpToolContext = {
      keyboard: () => connectedKeyboard(sourceRef.current),
      now: () => Date.now(),
      writer: {
        actions: () => sourceRef.current.actions ?? null,
        approve: requestMcpApproval,
        clearKeymapHistory: () => sourceRef.current.keymapEditorRef?.current?.clearHistory(),
      },
    }
    return window.vialAPI.mcpOnRequest((request) => void answerMcpRequest(request, context))
  }, [])
}
