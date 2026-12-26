// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { act, renderHook } from '@testing-library/react'
import type { McpRequest } from '../../../shared/types/mcp'
import { MCP_TOOLS, runMcpTool } from '../mcp-tool-registry'
import { answerMcpRequest, RENDER_WAIT_MS, useMcpBridgeHost } from '../use-mcp-bridge-host'
import { runSerializedWrite } from '../run-approved-write'
import { approveMcpRequest, rejectMcpRequest } from '../approval-store'
import type { McpToolContext } from '../tools/context'
import { emptyState } from '../../hooks/keyboard-types'

const context: McpToolContext = { keyboard: () => null, now: () => 0 }
const MCP_TOOLS_OVERRIDE: Record<string, (args: unknown, ctx: McpToolContext) => unknown> = { ...MCP_TOOLS }

const mcpRespond = vi.fn()
const windowShow = vi.fn()
const unsubscribe = vi.fn()
let listener: ((request: McpRequest) => void) | undefined
const mcpOnRequest = vi.fn((callback: (request: McpRequest) => void) => {
  listener = callback
  return unsubscribe
})

let cancelListener: ((id: number) => void) | undefined
const stopCancels = vi.fn()
const mcpOnCancel = vi.fn((callback: (id: number) => void) => {
  cancelListener = callback
  return stopCancels
})

beforeEach(() => {
  mcpRespond.mockReset().mockResolvedValue(undefined)
  windowShow.mockReset().mockResolvedValue(true)
  stopCancels.mockReset()
  unsubscribe.mockReset()
  listener = undefined
  Object.defineProperty(window, 'vialAPI', {
    value: { mcpRespond, mcpOnRequest, mcpOnCancel, windowShow },
    configurable: true,
    writable: true,
  })
})

afterEach(() => {
  vi.restoreAllMocks()
})

describe('runMcpTool', () => {
  it('answers ping with pong and the app version', async () => {
    expect(await runMcpTool('ping', {}, context)).toEqual({ result: { pong: true, appVersion: '0.1.0' } })
  })

  it('answers an unknown tool, or an inherited name, with an error', async () => {
    expect(await runMcpTool('nope', {}, context)).toEqual({ error: 'unknown tool nope' })
    expect(await runMcpTool('toString', {}, context)).toEqual({ error: 'unknown tool toString' })
  })

  it('turns a failing handler into an error and nothing into null', async () => {
    const tools = {
      fails: () => {
        throw new Error('broken')
      },
      rejects: () => Promise.reject('no'),
      empty: () => undefined,
    }
    expect(await runMcpTool('fails', {}, context, tools)).toEqual({ error: 'broken' })
    expect(await runMcpTool('rejects', {}, context, tools)).toEqual({ error: 'no' })
    expect(await runMcpTool('empty', {}, context, tools)).toEqual({ result: null })
  })

  it('passes the arguments on', async () => {
    const handler = vi.fn(() => 1)
    await runMcpTool('echo', { a: 1 }, context, { echo: handler })
    expect(handler).toHaveBeenCalledWith({ a: 1 }, context)
  })

  it('lists ping first, then the read tools', () => {
    expect(Object.keys(MCP_TOOLS)[0]).toBe('ping')
    expect(Object.keys(MCP_TOOLS)).toContain('get_keymap')
  })
})

describe('useMcpBridgeHost', () => {
  it('answers each request by its id and unsubscribes on unmount', async () => {
    const { unmount } = renderHook(() => useMcpBridgeHost({ keyboard: emptyState(), deviceName: null }, false))
    expect(mcpOnRequest).toHaveBeenCalledTimes(1)
    listener?.({ id: 5, tool: 'ping', args: null })
    listener?.({ id: 6, tool: 'missing', args: null })
    await vi.waitFor(() => expect(mcpRespond).toHaveBeenCalledTimes(2))
    expect(mcpRespond).toHaveBeenCalledWith(5, { result: { pong: true, appVersion: '0.1.0' } })
    expect(mcpRespond).toHaveBeenCalledWith(6, { error: 'unknown tool missing' })
    unmount()
    expect(unsubscribe).toHaveBeenCalledTimes(1)
    expect(stopCancels).toHaveBeenCalledTimes(1)
  })

  it('aborts the signal of a request the bridge cancels', async () => {
    let seen: AbortSignal | undefined
    const waits = vi.fn((_args: unknown, ctx: McpToolContext) => {
      seen = ctx.signal
      return new Promise((resolve) => ctx.signal?.addEventListener('abort', () => resolve('stopped')))
    })
    MCP_TOOLS_OVERRIDE.waits = waits
    renderHook(() => useMcpBridgeHost({ keyboard: emptyState(), deviceName: null }, false, MCP_TOOLS_OVERRIDE))
    listener?.({ id: 9, tool: 'waits', args: null })
    await vi.waitFor(() => expect(seen).toBeDefined())
    cancelListener?.(9)
    await vi.waitFor(() => expect(mcpRespond).toHaveBeenCalledWith(9, { result: 'stopped' }))
  })

  it('starts a queued write only once the page rendered the one before it', async () => {
    const source = (layers: number) => ({ keyboard: { ...emptyState(), uid: '0x1', layers }, deviceName: 'Board' })
    let rerender: ((props: { layers: number }) => void) | undefined
    const tools = {
      ...MCP_TOOLS_OVERRIDE,
      // Its state reaches the page in a render after its promise resolved.
      write: (_args: unknown, ctx: McpToolContext) => runSerializedWrite(ctx, async () => {
        setTimeout(() => rerender?.({ layers: 2 }), 50)
      }),
      read: (_args: unknown, ctx: McpToolContext) => runSerializedWrite(ctx, async () => ctx.keyboard()?.state.layers),
    }
    const hook = renderHook(({ layers }) => useMcpBridgeHost(source(layers), false, tools), { initialProps: { layers: 1 } })
    rerender = (props) => act(() => hook.rerender(props))
    listener?.({ id: 1, tool: 'write', args: null })
    listener?.({ id: 2, tool: 'read', args: null })
    await vi.waitFor(() => expect(mcpRespond).toHaveBeenCalledWith(2, { result: 2 }))
  })

  it('logs a failed answer instead of throwing', async () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => {})
    mcpRespond.mockRejectedValue(new Error('gone'))
    await expect(answerMcpRequest({ id: 1, tool: 'ping', args: null }, context)).resolves.toBeUndefined()
    expect(error).toHaveBeenCalled()
  })
})

describe('useMcpBridgeHost auto-approve', () => {
  // Asks for approval as a queued write does (run-approved-write.ts).
  const tools = {
    ask: (_args: unknown, ctx: McpToolContext) => runSerializedWrite(ctx, async (signal) => {
      const outcome = await ctx.writer!.approve({ tool: 'set_keys', backup: true }, signal)
      ctx.writer!.endApproval()
      return outcome
    }),
  }
  const source = { keyboard: emptyState(), deviceName: null }
  const host = (autoApprove: boolean) =>
    renderHook(({ auto }) => useMcpBridgeHost(source, auto, tools), { initialProps: { auto: autoApprove } })

  it('asks the user and brings the window up while it is off', async () => {
    host(false)
    listener?.({ id: 1, tool: 'ask', args: null })
    await vi.waitFor(() => expect(windowShow).toHaveBeenCalledTimes(1), { timeout: RENDER_WAIT_MS * 3 })
    expect(mcpRespond).not.toHaveBeenCalled()
    act(() => rejectMcpRequest())
    await vi.waitFor(() => expect(mcpRespond).toHaveBeenCalledWith(1, { result: 'rejected' }))
  })

  it('approves without asking and leaves the window alone while it is on', async () => {
    host(true)
    listener?.({ id: 1, tool: 'ask', args: null })
    await vi.waitFor(() => expect(mcpRespond).toHaveBeenCalledWith(1, { result: 'approved' }), { timeout: RENDER_WAIT_MS * 3 })
    expect(windowShow).not.toHaveBeenCalled()
  })

  it('takes the setting of the moment each request asks, not of when it arrived', async () => {
    const hook = host(false)
    listener?.({ id: 1, tool: 'ask', args: null })
    listener?.({ id: 2, tool: 'ask', args: null })
    await vi.waitFor(() => expect(windowShow).toHaveBeenCalledTimes(1), { timeout: RENDER_WAIT_MS * 3 })
    hook.rerender({ auto: true })
    act(() => approveMcpRequest())
    // The second write first waits for the page to render the first one.
    await vi.waitFor(() => expect(mcpRespond).toHaveBeenCalledWith(2, { result: 'approved' }), { timeout: RENDER_WAIT_MS * 3 })
    expect(windowShow).toHaveBeenCalledTimes(1)
  })

  it('still asks when the window cannot be shown', async () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => {})
    windowShow.mockRejectedValue(new Error('no window'))
    host(false)
    listener?.({ id: 1, tool: 'ask', args: null })
    await vi.waitFor(() => expect(error).toHaveBeenCalled(), { timeout: RENDER_WAIT_MS * 3 })
    act(() => approveMcpRequest())
    await vi.waitFor(() => expect(mcpRespond).toHaveBeenCalledWith(1, { result: 'approved' }))
  })
})
