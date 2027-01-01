// SPDX-License-Identifier: GPL-2.0-or-later
//
// View Matrix on the virtual keyboard: the edit mode, the matrix wires, a
// selected key, a position two keys share, and a keyboard whose matrix is one
// row of direct pins.

import { join } from 'node:path'
import { test } from 'vitest'
import type { App } from '../helpers/app'
import { shootWindow } from './camera'
import { captureDesktop, connectEditor, launch } from './setup'
import { choose } from './ui'

async function editMatrix(app: App): Promise<void> {
  await app.click('menu-button')
  await app.click('overlay-view-matrix-edit')
  await app.shown('view-matrix-keyboard')
}

async function closeMatrix(app: App): Promise<void> {
  await app.click('view-matrix-close')
  await app.gone('view-matrix-keyboard')
}

test('captures View Matrix', async (context) => {
  const desktop = await captureDesktop(context)
  const app = await launch(desktop)
  await connectEditor(app)

  await app.click('menu-button')
  await app.click('overlay-tabs-tab-tools')
  await app.click('overlay-view-matrix-edit')
  await shootWindow(app, 'view-matrix-mode')
  await app.click('view-matrix-wires-toggle')
  await closeMatrix(app)
  await shootWindow(app, 'view-matrix-wires')

  await editMatrix(app)
  await app.click('view-matrix-wires-toggle')
  const board = (await app.shown('view-matrix-keyboard')).bounds
  // The second key of the second row.
  await app.clickAt(board.x + 111, board.y + 83)
  await app.shown('view-matrix-row-select')
  await shootWindow(app, 'view-matrix-selected')
  // Moved onto the row above, the key shares its position with another.
  await choose(app, 'view-matrix-row-select', '0')
  await app.clickAt(board.x + 6, board.y + 6)
  await shootWindow(app, 'view-matrix-duplicate')
  await app.click('view-matrix-reset-button')
  await app.click('view-matrix-reset-confirm-button')
  await closeMatrix(app)

  await app.click('disconnect-button')
  await app.shown('dummy-button')
  desktop.chooseFiles(join(import.meta.dirname, 'fixtures', 'direct-pin.json'))
  await app.click('dummy-button')
  await app.keyboardShown()
  await editMatrix(app)
  const pins = (await app.shown('view-matrix-keyboard')).bounds
  // The last key of the top row.
  await app.clickAt(pins.x + 29 + 54 * 5, pins.y + 29)
  await choose(app, 'view-matrix-row-select', '5')
  await shootWindow(app, 'view-matrix-direct-pin')
})
