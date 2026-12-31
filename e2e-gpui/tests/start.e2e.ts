// SPDX-License-Identifier: GPL-2.0-or-later
//
// The first start on an empty folder, and a changed key and setting kept over
// a restart.

import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from 'vitest'
import { App } from '../helpers/app'
import { desktopFor } from '../helpers/session'

test('starts on an empty folder and opens the virtual keyboard', async (context) => {
  const desktop = await desktopFor(context)
  const app = await App.launch(desktop)
  expect(await app.label('device-button-0')).toBe('Virtual Keyboard 7a79:f063')
  await app.connect()
  expect(await app.label('layer-label')).toBe('Layer 0')
  // The keyboard is opened without asking for the unlock.
  expect(await app.exists('unlock-dialog')).toBe(false)
  expect((await app.keyboard({})).unlocked).toBe(false)
  expect(existsSync(join(desktop.userData, 'logs', 'pipette-0.log'))).toBe(false)
  expect(await app.quit()).toBe(0)
  expect(existsSync(join(desktop.userData, 'config.json'))).toBe(true)
  expect(existsSync(join(desktop.userData, 'quit-pending.json'))).toBe(false)
})

test('keeps a changed key and a setting over a restart', async (context) => {
  const desktop = await desktopFor(context)
  let app = await App.launch(desktop)
  await app.connect()
  // Exchanges 1 and 2, which leaves a step to undo.
  await app.drag(await app.topKeyAt(1), await app.topKeyAt(2))
  await app.when('undo-button', 'to be on', (e) => e.disabled !== true)
  // Auto Move is on at first; the status bar names it while it is.
  await app.shown('auto-advance-status')
  await app.click('menu-button')
  await app.click('overlay-tabs-tab-tools')
  await app.toggle('auto-advance-row')
  await app.gone('auto-advance-status')
  expect(await app.quit()).toBe(0)

  const keyboards = join(desktop.userData, 'sync', 'keyboards')
  const [uid] = readdirSync(keyboards)
  const settings = JSON.parse(readFileSync(join(keyboards, uid, 'pipette_settings.json'), 'utf8')) as {
    autoAdvance: boolean
  }
  expect(settings.autoAdvance).toBe(false)

  app = await App.launch(desktop)
  // The last keyboard is opened again, and its setting is the stored one.
  await app.shown('primary-pane')
  expect(await app.exists('auto-advance-status')).toBe(false)
  expect(await app.quit()).toBe(0)
})
