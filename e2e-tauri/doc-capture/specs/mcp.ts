// SPDX-License-Identifier: GPL-2.0-or-later
//
// The MCP screenshots: the MCP Integration toggle with the client
// configuration in Settings → Tools, and the approval modal of a set_keys
// call. The call comes from the pipette-mcp sidecar started over stdio as
// an MCP client would; the capture rejects it, so nothing is written.
//
// Settings is only reachable from the device-selector screen, so it is
// captured before the virtual keyboard is connected. Both screenshots are
// cropped to the modal.
//
//   pnpm doc:screenshots --spec e2e-tauri/doc-capture/specs/mcp.ts

import { spawn, type ChildProcessWithoutNullStreams } from 'node:child_process'
import { createInterface } from 'node:readline'
import { browser } from '@wdio/globals'
import { VIRTUAL_DEVICE_NAME, vialApi } from '../../helpers/app'
import {
  captureNamed,
  connectToDevice,
  dismissNotificationModal,
  outputDirectory,
  prepareCapture,
  resetToEditorMode,
  waitForUnlockDialog,
} from '../common'
import { Page } from '../page'

interface McpStatus { listening: boolean; userData: string; sidecarPath: string | null }
interface Keymap { keys: { row: number; col: number }[] }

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
      const timer = setTimeout(() => {
        this.waiting.delete(id)
        reject(new Error(`${method} got no answer`))
      }, CALL_TIMEOUT_MS)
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

  /** The tool's JSON answer, or null when the tool answered with an error. */
  async call<T>(name: string, args: Record<string, unknown> = {}): Promise<T | null> {
    const message = await this.request('tools/call', { name, arguments: args })
    const result = message.result as { content: { text: string }[]; isError?: boolean } | undefined
    if (!result || result.isError) return null
    return JSON.parse(result.content[0].text) as T
  }
}

describe('MCP screenshots', () => {
  let sidecar: ChildProcessWithoutNullStreams | undefined

  after(() => {
    sidecar?.kill()
  })

  it('captures the MCP settings and the approval modal', async () => {
    const page = new Page()
    await prepareCapture(page)

    console.log('\n--- Settings → Tools: MCP Integration ---')
    await page.locator('[data-testid="settings-button"]').click()
    const settings = page.locator('[data-testid="settings-modal"]')
    await settings.waitFor({ state: 'visible', timeout: 10_000 })
    await page.locator('[data-testid="settings-tab-tools"]').click()
    const toggle = page.locator('[data-testid="settings-mcp-toggle"]')
    await toggle.scrollIntoViewIfNeeded()
    await toggle.click()
    const status = await browser.waitUntil(
      async () => {
        const read = await vialApi<McpStatus>('mcpStatus')
        return read.listening ? read : false
      },
      { timeoutMsg: 'the MCP bridge did not start listening' },
    )
    if (!status.sidecarPath) throw new Error('the debug build has no pipette-mcp sidecar next to it')

    const clientConfig = page.locator('[data-testid="settings-mcp-client-config"]')
    await page.locator('[data-testid="settings-mcp-snippet"]').waitFor({ state: 'attached', timeout: 10_000 })
    await clientConfig.scrollIntoViewIfNeeded()
    await clientConfig.waitFor({ state: 'visible', timeout: 10_000 })
    // The status line follows the bridge on its own poll.
    await page.locator('[data-testid="settings-mcp-status"]', { hasText: 'Waiting for MCP clients' })
      .waitFor({ state: 'visible', timeout: 10_000 })
    await page.waitForTimeout(300)
    await captureNamed(page, 'settings-mcp', { element: settings })

    await page.keyboard.press('Escape')
    await settings.waitFor({ state: 'hidden', timeout: 10_000 })

    console.log('\n--- MCP approval modal ---')
    const connected = await connectToDevice(page, VIRTUAL_DEVICE_NAME)
    if (!connected) throw new Error(`Device "${VIRTUAL_DEVICE_NAME}" not found`)
    await dismissNotificationModal(page)
    await waitForUnlockDialog(page)
    await dismissNotificationModal(page)
    await resetToEditorMode(page)

    sidecar = spawn(status.sidecarPath, ['--user-data', status.userData], { stdio: 'pipe' })
    const mcp = new McpClient(sidecar)
    await mcp.request('initialize', {
      protocolVersion: '2025-06-18',
      capabilities: {},
      clientInfo: { name: 'doc-capture', version: '0' },
    })
    mcp.notify('notifications/initialized')
    await browser.waitUntil(async () => (await mcp.call<{ connected: boolean }>('get_status'))?.connected === true, {
      timeoutMsg: 'get_status did not report the virtual keyboard',
    })

    const keymap = await mcp.call<Keymap>('get_keymap', { layer: 0 })
    if (!keymap || keymap.keys.length < 2) throw new Error('get_keymap returned no keys')
    const changes = [
      { layer: 0, ...keymap.keys[0], keycode: 'KC_F23' },
      { layer: 0, ...keymap.keys[1], keycode: 'KC_F24' },
    ]
    const written = mcp.call('set_keys', { changes })

    const modal = page.locator('[data-testid="mcp-approval-modal"]')
    await modal.waitFor({ state: 'visible', timeout: CALL_TIMEOUT_MS })
    await page.waitForTimeout(300)
    await captureNamed(page, 'mcp-approval', { element: modal })

    await page.locator('[data-testid="mcp-approval-reject"]').click()
    if ((await written) !== null) throw new Error('set_keys succeeded although it was rejected')

    console.log(`\nScreenshots saved to: ${outputDirectory()}`)
  })
})
