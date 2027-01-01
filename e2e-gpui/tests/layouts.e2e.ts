// SPDX-License-Identifier: GPL-2.0-or-later
//
// A layout saved under a name, written to a file and read back through the
// file chooser of the desktop.

import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from 'vitest'
import { App } from '../helpers/app'
import { filesUnder } from '../helpers/files'
import { desktopFor } from '../helpers/session'
import { until } from '../helpers/until'
import { closeWindow } from '../helpers/x11'

test('saves a layout, writes it to a file and reads it back through the file dialog', async (context) => {
  const desktop = await desktopFor(context)
  const app = await App.launch(desktop)
  await app.connect()
  await app.click('menu-button')
  await app.shown('overlay-data-panel')
  await app.click('layout-store-save-input')
  await app.type('Daily')
  await app.key('enter')
  await app.shown('layout-store-list')
  const snapshots = join(desktop.userData, 'sync', 'keyboards')
  await until('the saved layout on disk', () => filesUnder(snapshots, '.json').some((f) => f.includes('snapshots')))

  const vil = join(desktop.root, 'daily.vil')
  desktop.chooseFiles(vil)
  await app.click('layout-store-current-export-vil')
  await until('the written file', () => existsSync(vil) && readFileSync(vil, 'utf8').includes('KC_Q'))
  await app.shown('layout-store-exported')

  // 1 and 2 are exchanged, then the file brings them back.
  await app.click('menu-button')
  await app.gone('layout-store-list')
  await app.drag(await app.topKeyAt(1), await app.topKeyAt(2))
  await app.when('undo-button', 'to be on', (e) => e.disabled !== true)
  await app.click('menu-button')
  await app.click('overlay-tabs-tab-tools')
  desktop.chooseFiles(vil)
  await app.click('overlay-import-vil')
  await app.unlock()
  await app.click('overlay-tabs-tab-data')
  const after = join(desktop.root, 'after.vil')
  await until('the file applied', async () => (await app.find('layout-store-current-export-vil'))?.disabled !== true)
  desktop.chooseFiles(after)
  await app.click('layout-store-current-export-vil')
  await until('the second file', () => existsSync(after))
  const keys = (path: string): string => JSON.stringify((JSON.parse(readFileSync(path, 'utf8')) as { layout: unknown }).layout)
  expect(keys(after)).toBe(keys(vil))
  expect(await app.quit()).toBe(0)

  // The keyboard of the last session comes back with its saved layouts.
  const again = await App.launch(desktop)
  await again.keyboardShown()
  await again.click('menu-button')
  await again.shown('layout-store-list')
  // So does the folder of the last export.
  await again.click('layout-store-current-export-keymap-c')
  await until('the dialog', () => desktop.fileDialogs().length === 4)
  expect(desktop.fileDialogs().map(({ folder }) => folder)).toEqual([desktop.env.HOME, '', desktop.root, desktop.root])
  expect(await again.quit()).toBe(0)
})

test('keeps a layout saved as the window is closed', async (context) => {
  const desktop = await desktopFor(context)
  const app = await App.launch(desktop)
  await app.connect()
  await app.click('menu-button')
  await app.shown('overlay-data-panel')
  await app.click('layout-store-save-input')
  await app.type('Last')
  await app.click('layout-store-save-submit')
  // Closing the only window quits, with the save just asked for.
  await closeWindow(desktop, app.pid)
  expect(await app.ended()).toBe(0)
  const files = filesUnder(join(desktop.userData, 'sync', 'keyboards'), '.pipette')
  expect(files).toHaveLength(1)
  expect(app.log()).not.toContain('not written in time')
})
