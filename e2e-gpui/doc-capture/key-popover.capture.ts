// SPDX-License-Identifier: GPL-2.0-or-later
//
// The Key Popover: as it opens, the Code tab, the Mod Mask and LT modes, and
// the Undo and Redo buttons.

import { test } from 'vitest'
import { shootWindow } from './camera'
import { captureDesktop, connectEditor, launch } from './setup'
import { openKeyPopover } from './ui'

test('captures the Key Popover', async (context) => {
  const desktop = await captureDesktop(context)
  const app = await launch(desktop)
  await connectEditor(app)

  await openKeyPopover(app)
  // The guide shows the popover as it opens in two places, under a name each.
  await shootWindow(app, 'key-popover-layer-sidebar')
  await shootWindow(app, 'key-popover-key')

  await app.click('popover-tab-code')
  await shootWindow(app, 'key-popover-code')

  await app.click('popover-tab-key')
  await app.click('popover-mode-mod-mask')
  await app.click('mod-LSft')
  await shootWindow(app, 'key-popover-modifier')

  await app.click('popover-mode-mod-mask')
  await app.click('popover-mode-lt')
  await shootWindow(app, 'key-popover-lt')

  // A keycode chosen from the list, which leaves an edit to undo.
  await app.click('popover-mode-lt')
  await app.click('popover-tab-key')
  await app.click('popover-result-KC_ESCAPE')
  await app.shown('popover-undo')
  await shootWindow(app, 'key-popover-undo')

  await app.key('escape')
  await app.gone('popover-search-input')
  await app.key('ctrl-z')
  await openKeyPopover(app)
  await app.shown('popover-redo')
  await shootWindow(app, 'key-popover-redo')
})
