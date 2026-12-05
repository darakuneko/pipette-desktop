// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom
// The MCP members: requests arrive as mcp:request events, and the bridge is
// told the page is ready only once the listener exists.

import { afterEach, describe, expect, it, vi } from 'vitest'
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { emit } from '@tauri-apps/api/event'
import { mcpApi } from '../api/mcp'

async function settle(): Promise<void> {
  for (let i = 0; i < 10; i++) await Promise.resolve()
}

afterEach(() => {
  clearMocks()
})

describe('mcpOnRequest', () => {
  it('marks the bridge ready after listening and passes each request on', async () => {
    const commands: string[] = []
    mockIPC((cmd) => {
      commands.push(cmd)
    }, { shouldMockEvents: true })
    const callback = vi.fn()
    const unsubscribe = mcpApi.mcpOnRequest(callback)
    await settle()
    expect(commands).toEqual(['mcp_ready'])

    await emit('mcp:request', { id: 3, tool: 'ping', args: {} })
    expect(callback).toHaveBeenCalledWith({ id: 3, tool: 'ping', args: {} })

    unsubscribe()
    await settle()
    await emit('mcp:request', { id: 4, tool: 'ping', args: {} })
    expect(callback).toHaveBeenCalledTimes(1)
  })

  it('does not mark the bridge ready when unsubscribed before listening finished', async () => {
    const commands: string[] = []
    mockIPC((cmd) => {
      commands.push(cmd)
    }, { shouldMockEvents: true })
    const unsubscribe = mcpApi.mcpOnRequest(vi.fn())
    unsubscribe()
    await settle()
    expect(commands).not.toContain('mcp_ready')
  })

  it('does not mark the bridge ready when listening fails', async () => {
    const commands: string[] = []
    const error = vi.spyOn(console, 'error').mockImplementation(() => {})
    mockIPC((cmd) => {
      commands.push(cmd)
      if (cmd === 'plugin:event|listen') throw new Error('denied')
    })
    mcpApi.mcpOnRequest(vi.fn())
    await settle()
    expect(commands).toEqual(['plugin:event|listen'])
    error.mockRestore()
  })
})
