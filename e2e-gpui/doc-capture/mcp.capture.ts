// SPDX-License-Identifier: GPL-2.0-or-later
//
// The MCP integration: its settings, and the approval a change from an MCP
// client waits for. The client is the app's own MCP server, run from beside
// the program.

import { dirname, join } from 'node:path'
import { test } from 'vitest'
import { programPath } from '../helpers/app'
import { McpClient } from '../helpers/mcp'
import { until } from '../helpers/until'
import { shootElement } from './camera'
import { captureDesktop, connectEditor, launch } from './setup'

test('captures the MCP settings and an approval', async (context) => {
  const desktop = await captureDesktop(context)
  const app = await launch(desktop)

  await app.settings('tools')
  await app.toggle('settings-mcp-row')
  await app.when('settings-mcp-row-detail', 'to be listening', (e) => e.label?.startsWith('Waiting') === true)
  await shootElement(app, 'settings-mcp', 'settings-modal')
  await app.click('settings-close')
  await app.gone('settings-modal')
  await connectEditor(app)

  const sidecar = join(dirname(programPath()), 'pipette-mcp')
  const mcp = await McpClient.start(sidecar, desktop.userData, desktop.env)
  context.onTestFinished(() => mcp.close())
  await until('the keymap over MCP', async () => ((await mcp.call('get_status')) as { shown: boolean }).shown)
  const { keys } = (await mcp.call('get_keymap', { layer: 0 })) as { keys: Array<{ row: number; col: number }> }
  const changes = ['KC_F23', 'KC_F24'].map((keycode, i) => ({
    layer: 0,
    row: keys[i].row,
    col: keys[i].col,
    keycode,
  }))
  // The call ends with the refusal below.
  const answer = mcp.call('set_keys', { changes }).catch(() => undefined)
  // The app numbers its approvals from 1.
  await shootElement(app, 'mcp-approval', 'mcp-approval-modal-1')
  await app.click('mcp-approval-reject')
  await answer
})
