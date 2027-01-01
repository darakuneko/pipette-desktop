// SPDX-License-Identifier: GPL-2.0-or-later
//
// The compact Typing View window, without and with its controls.

import { test } from 'vitest'
import { until } from '../helpers/until'
import { shootWindow, WINDOW } from './camera'
import { captureDesktop, clickThroughUnlock, connectEditor, launch } from './setup'
import { pause } from './ui'

const COMPACT = { width: 400, height: 157 }
const ROOMY = { width: 400, height: 300 }
/** Time for the app's own sizing of the window to be done. */
const SIZED_MS = 1_500

test('captures the compact view-only window', async (context) => {
  const desktop = await captureDesktop(context)
  const app = await launch(desktop)
  await connectEditor(app)
  await clickThroughUnlock(app, 'view-only-button')
  await app.gone('primary-pane')
  // Entering the view, the app gives the window the view's own size.
  await until('the view-only window', async () => (await app.windows())[0].width !== WINDOW.width)
  await pause(SIZED_MS)
  await app.resize(COMPACT.width, COMPACT.height)
  await until('the compact window', async () => (await app.windows())[0].width === COMPACT.width)
  await app.when('typing-keymap', 'to fit the window', (e) => e.bounds.width <= COMPACT.width)
  // The X server keeps the picture of the larger window until the app draws
  // the new one.
  await pause(SIZED_MS)
  await shootWindow(app, 'view-only-compact', { size: COMPACT, keepPointer: true })

  // The controls need a taller window. A click on it brings them up.
  await app.resize(ROOMY.width, ROOMY.height)
  await until('the taller window', async () => (await app.windows())[0].height === ROOMY.height)
  await pause(SIZED_MS)
  await app.clickAt(ROOMY.width / 2, ROOMY.height / 2)
  await app.shown('typing-view-menu')
  await shootWindow(app, 'view-only-controls', { size: ROOMY, keepPointer: true })
})
