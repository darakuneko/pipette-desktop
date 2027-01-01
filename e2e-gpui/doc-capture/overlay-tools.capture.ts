// SPDX-License-Identifier: GPL-2.0-or-later
//
// The Settings / Import and Save tabs of the keymap's side panel, and the
// layer preview settings opened from the first.

import { test } from 'vitest'
import { shootElement, shootWindow } from './camera'
import { captureDesktop, connectEditor, launch } from './setup'

test('captures the side panel of the keymap', async (context) => {
  const desktop = await captureDesktop(context)
  const app = await launch(desktop)
  await connectEditor(app)

  await app.click('menu-button')
  await app.click('overlay-tabs-tab-tools')
  await shootWindow(app, 'overlay-tools')

  await app.click('overlay-layer-hover-preview-edit')
  await shootElement(app, 'layer-preview-settings', 'layer-preview-settings')
  await app.click('layer-preview-settings-close')
  await app.gone('layer-preview-settings')

  await app.click('overlay-tabs-tab-data')
  // The guide shows the Save tab in two places, under a name each.
  await shootWindow(app, 'overlay-save')
  await shootWindow(app, 'editor-settings-save')
})
