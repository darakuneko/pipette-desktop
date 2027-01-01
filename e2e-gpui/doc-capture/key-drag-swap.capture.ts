// SPDX-License-Identifier: GPL-2.0-or-later
//
// A key being dragged onto the next key, with the marks of both. The drag is
// cancelled before the release, so nothing is written.

import { test } from 'vitest'
import { shootElement } from './camera'
import { captureDesktop, connectEditor, launch } from './setup'

test('captures a key being dragged onto the next key', async (context) => {
  const desktop = await captureDesktop(context)
  const app = await launch(desktop)
  await connectEditor(app)

  const board = (await app.shown('keymap-keyboard')).bounds
  // Two letter keys side by side on the home row.
  const [from, to, y] = [board.x + 123, board.x + 177, board.y + 137]
  await app.pointer('down', from, y)
  // A first short move starts the drag on its key.
  await app.pointer('move', from + 10, y)
  await app.pointer('move', to, y)
  await shootElement(app, 'key-drag-swap', 'primary-pane', { keepPointer: true })

  await app.key('escape')
  await app.pointer('move', 2, 2)
  await app.pointer('up', 2, 2)
})
