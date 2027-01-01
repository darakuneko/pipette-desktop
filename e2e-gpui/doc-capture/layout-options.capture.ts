// SPDX-License-Identifier: GPL-2.0-or-later
//
// The layout options of a keyboard definition that has them, as it is opened
// from a file and after another layout is chosen.

import { join } from 'node:path'
import { test } from 'vitest'
import { shootWindow } from './camera'
import { captureDesktop, launch } from './setup'
import { choose, hovered } from './ui'

test('captures the layout options', async (context) => {
  const desktop = await captureDesktop(context)
  const app = await launch(desktop)
  desktop.chooseFiles(join(import.meta.dirname, 'fixtures', 'layout-options.json'))
  await app.click('dummy-button')
  await app.keyboardShown()

  await app.click('menu-button')
  await app.click('overlay-tabs-tab-layout')
  await hovered(app, 'menu-button')
  await shootWindow(app, 'layout-options-open', { keepPointer: true })

  await choose(app, 'layout-select-option-1', 'Macro Pad (2x2)')
  await app.click('overlay-tabs-tab-layout')
  await hovered(app, 'menu-button')
  await shootWindow(app, 'layout-options-changed', { keepPointer: true })
})
