// SPDX-License-Identifier: GPL-2.0-or-later
//
// An MCP write end to end: with the integration on and the virtual
// keyboard connected, the spec starts the pipette-mcp sidecar over stdio
// as an MCP client would, calls set_keys, approves it in the app's
// approval modal, reads the key back with get_keymap, and restores the
// backup the write saved with restore_snapshot (approved, then unlocked).
// It then sets a combo (approved, read back with get_dynamic_entries) and
// saves a practice text, which needs no approval. Last, it approves a write
// with the auto-approve button, after which set_keys writes with nothing to
// answer.
// The tests share one app session and run in order.

import { spawn, type ChildProcessWithoutNullStreams } from 'node:child_process'
import { createInterface } from 'node:readline'
import { $, browser, expect } from '@wdio/globals'
import { clickInPage, connectVirtualKeyboard, tid, unlockIfAsked, vialApi } from '../helpers/app'
import { waitForPage } from '../helpers/resident'

interface McpStatus { listening: boolean; userData: string; sidecarPath: string | null }
interface ToolResult { content: { type: string; text: string }[]; isError?: boolean }
interface Combo { index: number; keys: string[]; output: string }
interface Keymap { keys: { row: number; col: number }[]; layers: { layer: number; keycodes: string[] }[] }

/** A keycode no key of the virtual keyboard holds. */
const NEW_KEYCODE = 'KC_F24'
/** Another, for the writes that turn auto-approve on and use it. */
const AUTO_KEYCODE = 'KC_F23'
const CALL_TIMEOUT_MS = 60_000

/** A minimal MCP client over the sidecar's stdio: one JSON-RPC message per
 *  line each way. */
class McpClient {
  private nextId = 1
  private readonly waiting = new Map<number, { resolve: (message: Record<string, unknown>) => void; reject: (err: Error) => void }>()

  constructor(private readonly child: ChildProcessWithoutNullStreams) {
    child.on('exit', () => this.failAll(new Error('the sidecar exited')))
    createInterface({ input: child.stdout }).on('line', (line) => {
      const message = JSON.parse(line) as Record<string, unknown>
      const answer = typeof message.id === 'number' ? this.waiting.get(message.id) : undefined
      if (answer) {
        this.waiting.delete(message.id as number)
        answer.resolve(message)
      }
    })
  }

  request(method: string, params: Record<string, unknown>): Promise<Record<string, unknown>> {
    const id = this.nextId++
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.waiting.delete(id)
        reject(new Error(`${method} got no answer`))
      }, CALL_TIMEOUT_MS)
      this.waiting.set(id, {
        resolve: (message) => {
          clearTimeout(timer)
          resolve(message)
        },
        reject: (err) => {
          clearTimeout(timer)
          reject(err)
        },
      })
      this.child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', id, method, params })}\n`)
    })
  }

  /** Settles every call still waiting with `err`. */
  failAll(err: Error): void {
    for (const { reject } of this.waiting.values()) reject(err)
    this.waiting.clear()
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
let started: McpClient | undefined

function mcp(): McpClient {
  if (!started) throw new Error('the sidecar was not started')
  return started
}
let target: { row: number; col: number; before: string }
let backupId: string

/** Starts a tool call whose failure is observed at once (so it is never an
 *  unhandled rejection while the test drives the modal) and awaited later. */
function startCall<T>(name: string, args: Record<string, unknown>): Promise<T> {
  const call = mcp().call<T>(name, args)
  call.catch(() => undefined)
  return call
}

async function approveInModal(): Promise<void> {
  await $(tid('mcp-approval-modal')).waitForDisplayed({ timeout: CALL_TIMEOUT_MS })
  await clickInPage(tid('mcp-approval-approve'))
}

async function keycodeAt(row: number, col: number): Promise<string> {
  const keymap = await mcp().call<Keymap>('get_keymap', { layer: 0 })
  const index = keymap.keys.findIndex((key) => key.row === row && key.col === col)
  return keymap.layers[0].keycodes[index]
}

describe('MCP writes', () => {
  after(() => {
    started?.failAll(new Error('the spec ended'))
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
    started = new McpClient(sidecar)
    const init = await mcp().request('initialize', {
      protocolVersion: '2025-06-18',
      capabilities: {},
      clientInfo: { name: 'e2e', version: '0' },
    })
    expect(init.result).toBeDefined()
    mcp().notify('notifications/initialized')
    // The keyboard counts as connected once its keymap has loaded.
    await browser.waitUntil(async () => (await mcp().call<{ shown: boolean }>('get_status')).shown, {
      timeoutMsg: 'get_status did not report the virtual keyboard',
    })
  })

  it('changes a key after the user approves it', async () => {
    const keymap = await mcp().call<Keymap>('get_keymap', { layer: 0 })
    const { row, col } = keymap.keys[0]
    target = { row, col, before: keymap.layers[0].keycodes[0] }
    expect(target.before).not.toBe(NEW_KEYCODE)
    const written = startCall<{ changed: boolean; backupId: string }>('set_keys', {
      changes: [{ layer: 0, row, col, keycode: NEW_KEYCODE }],
    })
    await approveInModal()
    const result = await written
    expect(result.changed).toBe(true)
    backupId = result.backupId
    expect(await keycodeAt(row, col)).toBe(NEW_KEYCODE)
    const backups = await mcp().call<{ backups: { id: string }[] }>('list_backups')
    expect(backups.backups[0].id).toBe(backupId)
  })

  it('restores the backup the write saved', async () => {
    const restored = startCall<{ changed: boolean }>('restore_snapshot', { id: backupId, source: 'backup' })
    await approveInModal()
    const restoreStarted = Date.now()
    await unlockIfAsked()
    expect((await restored).changed).toBe(true)
    // From the approval to the answer: the time a full restore takes.
    console.log(`[mcp-write] restore after approval took ${Date.now() - restoreStarted} ms`)
    expect(await keycodeAt(target.row, target.col)).toBe(target.before)
  })

  it('sets a combo after the user approves it', async () => {
    const entries = await mcp().call<{ combo: Combo[] }>('get_dynamic_entries')
    const index = entries.combo.length - 1
    expect(entries.combo[index].output).not.toBe(NEW_KEYCODE)
    const written = startCall<{ changed: boolean }>('set_combo', { index, keys: ['KC_J', 'KC_K'], output: NEW_KEYCODE })
    await approveInModal()
    expect((await written).changed).toBe(true)
    const after = await mcp().call<{ combo: Combo[] }>('get_dynamic_entries')
    expect(after.combo[index]).toEqual({ index, keys: ['KC_J', 'KC_K'], output: NEW_KEYCODE })
  })

  it('saves a practice text without asking', async () => {
    const name = `MCP drill ${Date.now()}`
    const saved = await mcp().call<{ saved: boolean; name: string; wordCount: number }>('save_practice_text', {
      name,
      text: 'the quick brown fox',
    })
    expect(saved).toMatchObject({ saved: true, name, wordCount: 4 })
    const texts = await vialApi<{ success: boolean; data?: { name: string }[] }>('typingTestTextStoreList')
    expect(texts.data?.some((text) => text.name === name)).toBe(true)
  })

  it('writes without asking once the auto-approve button was used', async () => {
    const set = (keycode: string) =>
      startCall<{ changed: boolean }>('set_keys', { changes: [{ layer: 0, row: target.row, col: target.col, keycode }] })
    const first = set(AUTO_KEYCODE)
    await $(tid('mcp-approval-modal')).waitForDisplayed({ timeout: CALL_TIMEOUT_MS })
    await clickInPage(tid('mcp-approval-auto'))
    expect((await first).changed).toBe(true)
    // Nothing is clicked from here on: the call answers by itself.
    expect((await set(NEW_KEYCODE)).changed).toBe(true)
    expect(await keycodeAt(target.row, target.col)).toBe(NEW_KEYCODE)
    await $(tid('mcp-approval-modal')).waitForExist({ reverse: true, timeout: CALL_TIMEOUT_MS })
    const config = await vialApi<{ mcpAutoApprove?: boolean }>('appConfigGetAll')
    expect(config.mcpAutoApprove).toBe(true)
  })
})
