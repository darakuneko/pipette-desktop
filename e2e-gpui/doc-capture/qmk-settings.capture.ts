// SPDX-License-Identifier: GPL-2.0-or-later
//
// The Tap-Hold settings after a value was changed and saved.

import { test } from 'vitest'
import { shootWindow } from './camera'
import { captureDesktop, connectEditor, launch } from './setup'

test('captures the Tap-Hold settings', async (context) => {
  const desktop = await captureDesktop(context)
  const app = await launch(desktop)
  await connectEditor(app)

  await app.click('picker-tab-tapDance')
  await app.click('tap-hold-settings-btn')
  // The tapping term.
  await app.click('qmk-field-7-0')
  await app.key('ctrl-a')
  await app.type('210')
  await app.click('qmk-save')
  await app.when('qmk-save-status', 'to read Saved', (e) => e.label === 'Saved')
  await shootWindow(app, 'tap-hold-settings')
})
