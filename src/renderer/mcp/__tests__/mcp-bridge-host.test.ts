// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { renderHook } from '@testing-library/react'
import type { McpRequest } from '../../../shared/types/mcp'
import { MCP_TOOLS, runMcpTool } from '../mcp-tool-registry'
import { answerMcpRequest, useMcpBridgeHost } from '../use-mcp-bridge-host'

const mcpRespond = vi.fn()
const unsubscribe = vi.fn()
let listener: ((request: McpRequest) => void) | undefined
const mcpOnRequest = vi.fn((callback: (request: McpRequest) => void) => {
  listener = callback
  return unsubscribe
})

beforeEach(() => {
  mcpRespond.mockReset().mockResolvedValue(undefined)
  unsubscribe.mockReset()
  listener = undefined
  Object.defineProperty(window, 'vialAPI', {
    value: { mcpRespond, mcpOnRequest },
    configurable: true,
    writable: true,
  })
})

afterEach(() => {
  vi.restoreAllMocks()
})

describe('runMcpTool', () => {
  it('answers ping with pong and the app version', async () => {
    expect(await runMcpTool('ping', {})).toEqual({ result: { pong: true, appVersion: '0.1.0' } })
  })

  it('answers an unknown tool, or an inherited name, with an error', async () => {
    expect(await runMcpTool('nope', {})).toEqual({ error: 'unknown tool nope' })
    expect(await runMcpTool('toString', {})).toEqual({ error: 'unknown tool toString' })
  })

  it('turns a failing handler into an error and nothing into null', async () => {
    const tools = {
      fails: () => {
        throw new Error('broken')
      },
      rejects: () => Promise.reject('no'),
      empty: () => undefined,
    }
    expect(await runMcpTool('fails', {}, tools)).toEqual({ error: 'broken' })
    expect(await runMcpTool('rejects', {}, tools)).toEqual({ error: 'no' })
    expect(await runMcpTool('empty', {}, tools)).toEqual({ result: null })
  })

  it('passes the arguments on', async () => {
    const handler = vi.fn(() => 1)
    await runMcpTool('echo', { a: 1 }, { echo: handler })
    expect(handler).toHaveBeenCalledWith({ a: 1 })
  })

  it('lists ping', () => {
    expect(Object.keys(MCP_TOOLS)).toEqual(['ping'])
  })
})

describe('useMcpBridgeHost', () => {
  it('answers each request by its id and unsubscribes on unmount', async () => {
    const { unmount } = renderHook(() => useMcpBridgeHost())
    expect(mcpOnRequest).toHaveBeenCalledTimes(1)
    listener?.({ id: 5, tool: 'ping', args: null })
    listener?.({ id: 6, tool: 'missing', args: null })
    await vi.waitFor(() => expect(mcpRespond).toHaveBeenCalledTimes(2))
    expect(mcpRespond).toHaveBeenCalledWith(5, { result: { pong: true, appVersion: '0.1.0' } })
    expect(mcpRespond).toHaveBeenCalledWith(6, { error: 'unknown tool missing' })
    unmount()
    expect(unsubscribe).toHaveBeenCalledTimes(1)
  })

  it('logs a failed answer instead of throwing', async () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => {})
    mcpRespond.mockRejectedValue(new Error('gone'))
    await expect(answerMcpRequest({ id: 1, tool: 'ping', args: null })).resolves.toBeUndefined()
    expect(error).toHaveBeenCalled()
  })
})
