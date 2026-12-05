// SPDX-License-Identifier: GPL-2.0-or-later
// Answers the MCP bridge's requests (src-tauri/src/mcp_bridge/mod.rs) for
// as long as the app runs, connected to a keyboard or not. useStartupPrompts
// (use-startup-prompts.ts) calls it, and App calls that before its
// disconnected view returns, so connecting does not drop the subscription.
// Every request gets exactly one answer; one the bridge cancels
// (`mcp:cancel`) has its handler's signal aborted.
// The keyboard App passes in is kept in a ref: the subscription stays
// put while handlers read the latest state.

import { useEffect, useRef } from 'react'
import type { McpRequest } from '../../shared/types/mcp'
import { MCP_TOOLS, runMcpTool, type McpToolRegistry } from './mcp-tool-registry'
import { connectedKeyboard, type McpKeyboardSource, type McpToolContext } from './tools/context'
import { endMcpApproval, requestMcpApproval } from './approval-store'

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

/** The longest a queued write waits for the page to render the one before
 *  it; a write that changed nothing App renders does not hold it longer. */
export const RENDER_WAIT_MS = 1000

export function useMcpBridgeHost(source: McpKeyboardSource, tools: McpToolRegistry = MCP_TOOLS): void {
  const sourceRef = useRef(source)
  sourceRef.current = source
  // Waiters of context.rendered, released after the next commit (sourceRef
  // holds that render's keyboard by then).
  const renderWaitersRef = useRef(new Set<() => void>())
  useEffect(() => {
    const waiters = [...renderWaitersRef.current]
    renderWaitersRef.current.clear()
    for (const release of waiters) release()
  })
  useEffect(() => {
    const context: McpToolContext = {
      keyboard: () => connectedKeyboard(sourceRef.current),
      now: () => Date.now(),
      writer: {
        actions: () => sourceRef.current.actions ?? null,
        approve: requestMcpApproval,
        endApproval: endMcpApproval,
        clearKeymapHistory: () => sourceRef.current.keymapEditorRef?.current?.clearHistory(),
      },
      rendered: () => new Promise<void>((resolve) => {
        const waiters = renderWaitersRef.current
        const release = () => {
          clearTimeout(timer)
          waiters.delete(release)
          resolve()
        }
        const timer = setTimeout(release, RENDER_WAIT_MS)
        waiters.add(release)
      }),
    }
    // A request the bridge cancels (timed out, its client gone) aborts the
    // signal its handler holds.
    const running = new Map<number, AbortController>()
    const stopCancels = window.vialAPI.mcpOnCancel((id) => running.get(id)?.abort())
    const stopRequests = window.vialAPI.mcpOnRequest((request) => {
      const controller = new AbortController()
      running.set(request.id, controller)
      void answerMcpRequest(request, { ...context, signal: controller.signal }, tools)
        .finally(() => running.delete(request.id))
    })
    return () => {
      stopRequests()
      stopCancels()
      for (const controller of running.values()) controller.abort()
    }
  }, [tools])
}
