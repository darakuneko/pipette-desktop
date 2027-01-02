// SPDX-License-Identifier: GPL-2.0-or-later
//
// The tray: closing the window hides it there, a second start brings it back,
// and the tray's Quit ends the app; a start into the tray with a keyboard that
// needs the unlock shows the window for it and hides again.

import { execFile } from 'node:child_process'
import { existsSync } from 'node:fs'
import { join } from 'node:path'
import { promisify } from 'node:util'
import { expect, test } from 'vitest'
import { settled } from '../doc-capture/camera'
import { App, programPath } from '../helpers/app'
import type { Desktop } from '../helpers/desktop'
import { keyboards, readJson, writeJson } from '../helpers/files'
import { desktopFor } from '../helpers/session'
import { until } from '../helpers/until'
import { closeWindow, windowCount } from '../helpers/x11'

const run = promisify(execFile)
const MENU = join(import.meta.dirname, '..', 'tools', 'tray-menu.py')

async function tray(desktop: Desktop, click?: string): Promise<{ menu: Array<{ label: string }> }> {
  const args = [MENU, desktop.state, ...(click === undefined ? [] : [click])]
  const { stdout } = await run('python3', args, { env: desktop.env })
  return JSON.parse(stdout) as { menu: Array<{ label: string }> }
}

test('closes into the tray, comes back at a second start and quits from the tray', async (context) => {
  const desktop = await desktopFor(context)
  writeJson(join(desktop.userData, 'config.json'), { trayResident: true })
  const app = await App.launch(desktop)
  await app.connect()
  await until('the tray item', () => existsSync(join(desktop.state, 'items.log')))
  await until('the keyboard in the tray menu', async () =>
    (await tray(desktop)).menu.some((row) => row.label.includes('Virtual Keyboard')),
  )
  const shown = await settled(app)
  await closeWindow(desktop, app.pid)
  await until('the window to hide', async () => (await windowCount(desktop, app.pid)) === 0)

  // A second start hands over to the first and ends at once.
  const second = run(programPath(), [], {
    env: { ...desktop.env, PIPETTE_USER_DATA_DIR: desktop.userData, PIPETTE_VIRTUAL_DEVICE: 'only', PIPETTE_E2E: '1' },
    timeout: 30_000,
  })
  await expect(second).resolves.toBeDefined()
  await until('the window to come back', async () => (await windowCount(desktop, app.pid)) === 1)
  // What it is drawn with was let go meanwhile.
  await until('the window to look as before', async () => (await settled(app)).data.equals(shown.data))

  await tray(desktop, 'Quit')
  expect(await app.ended()).toBe(0)
  expect(existsSync(join(desktop.userData, 'quit-pending.json'))).toBe(false)
})

test('starts in the tray, shows the unlock a restored view needs and hides again', async (context) => {
  const desktop = await desktopFor(context)
  let app = await App.launch(desktop)
  await app.connect()
  await app.click('view-only-button')
  await app.unlock()
  await app.shown('typing-view-only')
  const [uid] = keyboards(desktop.userData)
  const settings = () => readJson<{ viewMode?: string }>(desktop.userData, 'sync', 'keyboards', uid, 'pipette_settings.json')
  await until('the stored view', () => settings().viewMode === 'typingView')
  expect(await app.quit()).toBe(0)

  const config = readJson(desktop.userData, 'config.json')
  writeJson(join(desktop.userData, 'config.json'), { ...config, trayResident: true, startInTray: true })
  app = await App.launch(desktop)
  await app.unlock()
  await until('the window to hide again', async () => (await windowCount(desktop, app.pid)) === 0)
  await tray(desktop, 'Quit')
  expect(await app.ended()).toBe(0)
})
