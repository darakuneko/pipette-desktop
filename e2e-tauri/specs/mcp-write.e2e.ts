// SPDX-License-Identifier: GPL-2.0-or-later
//
// An MCP write end to end: with the integration on and the virtual
// keyboard connected, the spec starts the pipette-mcp sidecar over stdio
// as an MCP client would, calls set_keys, approves it in the app's
// approval modal, reads the key back with get_keymap, and restores the
// backup the write saved with restore_snapshot (approved, then unlocked).
// The tests share one app session and run in order.

import { spawn, type ChildProcessWithoutNullStreams } from 'node:child_process'
import { createInterface } from 'node:readline'
import { $, browser, expect } from '@wdio/globals'
import { clickInPage, connectVirtualKeyboard, tid, unlockIfAsked, vialApi } from '../helpers/app'
import { waitForPage } from '../helpers/resident'

interface McpStatus { listening: boolean; userData: string; sidecarPath: string | null }
interface ToolResult { content: { type: string; text: string }[]; isError?: boolean }
interface Keymap { keys: { row: number; col: number }[]; layers: { layer: number; keycodes: string[] }[] }

/** A keycode no key of the virtual keyboard holds. */
const NEW_KEYCODE = 'KC_F24'
const CALL_TIMEOUT_MS = 60_000

/** A minimal MCP client over the sidecar's stdio: one JSON-RPC message per
 *  line each way. */
class McpClient {
  private nextId = 1
  private readonly waiting = new Map<number, (message: Record<string, unknown>) => void>()

  constructor(private readonly child: ChildProcessWithoutNullStreams) {
    createInterface({ input: child.stdout }).on('line', (line) => {
      const message = JSON.parse(line) as Record<string, unknown>
      const answer = typeof message.id === 'number' ? this.waiting.get(message.id) : undefined
      if (answer) {
        this.waiting.delete(message.id as number)
        answer(message)
      }
    })
  }

  request(method: string, params: Record<string, unknown>): Promise<Record<string, unknown>> {
    const id = this.nextId++
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error(`${method} got no answer`)), CALL_TIMEOUT_MS)
      this.waiting.set(id, (message) => {
        clearTimeout(timer)
        resolve(message)
      })
      this.child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', id, method, params })}\n`)
    })
  }

  notify(method: string): void {
    this.child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', method })}\n`)
  }

  /** The tool's JSON answer; a tool error fails. */
  async call<T>(name: string, args: Record<string, unknown> = {}): Promise<T> {
    const message = await this.request('tools/call', { name, arguments: args })
    const result = message.result as ToolResult | undefined
    if (!result || result.isError) throw new Error(`${name} failed: ${JSON.stringify(message)}`)
    return JSON.parse(result.content[0].text) as T
  }
}

let sidecar: ChildProcessWithoutNullStreams | undefined
let client: McpClient
let target: { row: number; col: number; before: string }
let backupId: string

async function approveInModal(): Promise<void> {
  await $(tid('mcp-approval-modal')).waitForDisplayed({ timeout: CALL_TIMEOUT_MS })
  await clickInPage(tid('mcp-approval-approve'))
}

async function keycodeAt(row: number, col: number): Promise<string> {
  const keymap = await client.call<Keymap>('get_keymap', { layer: 0 })
  const index = keymap.keys.findIndex((key) => key.row === row && key.col === col)
  return keymap.layers[0].keycodes[index]
}

describe('MCP writes', () => {
  after(() => {
    sidecar?.kill()
  })

  it('turns MCP on with the virtual keyboard connected', async () => {
    await waitForPage()
    await connectVirtualKeyboard()
    await vialApi('appConfigSet', 'mcpEnabled', true)
    const status = await browser.waitUntil(
      async () => {
        const read = await vialApi<McpStatus>('mcpStatus')
        return read.listening ? read : false
      },
      { timeoutMsg: 'the MCP bridge did not start listening' },
    )
    if (!status.sidecarPath) throw new Error('the debug build has no pipette-mcp sidecar next to it')
    sidecar = spawn(status.sidecarPath, ['--user-data', status.userData], { stdio: 'pipe' })
    client = new McpClient(sidecar)
    const init = await client.request('initialize', {
      protocolVersion: '2025-06-18',
      capabilities: {},
      clientInfo: { name: 'e2e', version: '0' },
    })
    expect(init.result).toBeDefined()
    client.notify('notifications/initialized')
    // The keyboard counts as connected once its keymap has loaded.
    await browser.waitUntil(async () => (await client.call<{ connected: boolean }>('get_status')).connected, {
      timeoutMsg: 'get_status did not report the virtual keyboard',
    })
  })

  it('changes a key after the user approves it', async () => {
    const keymap = await client.call<Keymap>('get_keymap', { layer: 0 })
    const { row, col } = keymap.keys[0]
    target = { row, col, before: keymap.layers[0].keycodes[0] }
    expect(target.before).not.toBe(NEW_KEYCODE)
    const written = client.call<{ changed: boolean; backupId: string }>('set_keys', {
      changes: [{ layer: 0, row, col, keycode: NEW_KEYCODE }],
    })
    await approveInModal()
    const result = await written
    expect(result.changed).toBe(true)
    backupId = result.backupId
    expect(await keycodeAt(row, col)).toBe(NEW_KEYCODE)
    const backups = await client.call<{ backups: { id: string }[] }>('list_backups')
    expect(backups.backups[0].id).toBe(backupId)
  })

  it('restores the backup the write saved', async () => {
    const restored = client.call<{ changed: boolean }>('restore_snapshot', { id: backupId, source: 'backup' })
    await approveInModal()
    await unlockIfAsked()
    expect((await restored).changed).toBe(true)
    expect(await keycodeAt(target.row, target.col)).toBe(target.before)
  })
})
