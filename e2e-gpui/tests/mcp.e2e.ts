// SPDX-License-Identifier: GPL-2.0-or-later
//
// A MCP client changes a key of the connected keyboard through the sidecar:
// the app asks first, and the backup the write saved puts the key back.

import { dirname, join } from 'node:path'
import { expect, test } from 'vitest'
import { App, programPath } from '../helpers/app'
import { writeJson } from '../helpers/files'
import { McpClient } from '../helpers/mcp'
import { desktopFor } from '../helpers/session'
import { until } from '../helpers/until'

interface Keymap {
  keys: Array<{ row: number; col: number }>
  layers: Array<{ keycodes: string[] }>
}

test('lets an MCP client change a key once approved, and restore it', async (context) => {
  const desktop = await desktopFor(context)
  writeJson(join(desktop.userData, 'config.json'), { mcpEnabled: true })
  const app = await App.launch(desktop)
  await app.connect()
  const sidecar = join(dirname(programPath()), 'pipette-mcp')
  const mcp = await McpClient.start(sidecar, desktop.userData, desktop.env)
  context.onTestFinished(() => mcp.close())
  await until('the keyboard over MCP', async () => (await mcp.call<{ shown: boolean }>('get_status')).shown)
  const keymap = await mcp.call<Keymap>('get_keymap', { layer: 0 })
  const { row, col } = keymap.keys[0]
  const before = keymap.layers[0].keycodes[0]
  const keycode = async (): Promise<string> => (await mcp.call<Keymap>('get_keymap', { layer: 0 })).layers[0].keycodes[0]

  const written = mcp.call<{ changed: boolean; backupId: string }>('set_keys', {
    changes: [{ layer: 0, row, col, keycode: 'KC_F13' }],
  })
  await app.click('mcp-approval-approve')
  const { backupId } = await written
  expect(await keycode()).toBe('KC_F13')

  const restored = mcp.call<{ changed: boolean }>('restore_snapshot', { id: backupId, source: 'backup' })
  await app.click('mcp-approval-approve')
  // A restore writes macros, which the lock refuses.
  await app.unlock()
  expect((await restored).changed).toBe(true)
  expect(await keycode()).toBe(before)
  expect(await app.quit()).toBe(0)
})
