// SPDX-License-Identifier: GPL-2.0-or-later
//
// The keycode picker's tab reorder mode, which a long press on a tab starts.

import { test } from 'vitest'
import { shootWindow } from './camera'
import { captureDesktop, connectEditor, launch } from './setup'
import { centre, pause } from './ui'

/** Longer than the app's long press. */
const HOLD_MS = 800

test('captures the keycode picker in reorder mode', async (context) => {
  const desktop = await captureDesktop(context)
  const app = await launch(desktop)
  await connectEditor(app)

  const tab = centre(await app.shown('picker-tab-macro'))
  await app.pointer('down', ...tab)
  await pause(HOLD_MS)
  await app.pointer('up', ...tab)
  await app.shown('keycode-tab-reorder-done')
  await shootWindow(app, 'keycode-tab-reorder')
})
