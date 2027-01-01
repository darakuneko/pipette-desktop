// SPDX-License-Identifier: GPL-2.0-or-later
//
// The Theme Packs window: the installed packs, two samples imported, and a
// search on the Hub.

import { join } from 'node:path'
import { test } from 'vitest'
import { shootElement } from './camera'
import { SAMPLE_PACKS, signedInHub } from './hub'
import { captureDesktop, launch } from './setup'

test('captures the Theme Packs window', async (context) => {
  const desktop = await captureDesktop(context)
  const hub = await signedInHub(context, desktop)
  await hub.publish('themes')
  const app = await launch(desktop, hub.env)
  await app.settings('tools')
  await app.click('settings-theme-packs-button')

  for (const file of ['catppuccin-mocha.json', 'tokyo-night.json']) {
    desktop.chooseFiles(join(SAMPLE_PACKS, 'themes', file))
    await app.click('theme-packs-import-button')
    await app.when('theme-packs-import-button', 'to take the next file', (e) => e.disabled !== true)
  }
  // Importing chooses the pack; the screenshots are in the light theme.
  await app.click('theme-packs-builtin-system')
  // Opened again, the window has no message of what was just done.
  await app.click('theme-packs-close')
  await app.gone('theme-packs-modal')
  await app.click('settings-theme-packs-button')
  await shootElement(app, 'theme-packs-installed', 'theme-packs-modal')

  await app.click('theme-packs-tab-hub')
  await app.click('theme-packs-search-input')
  await app.type('Solarized')
  await app.click('theme-packs-search-button')
  await shootElement(app, 'theme-packs-hub', 'theme-packs-modal')
})
