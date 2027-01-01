// SPDX-License-Identifier: GPL-2.0-or-later
//
// The Language Packs window: the installed packs, with the Japanese sample
// imported, and a search on the Hub.

import { join } from 'node:path'
import { test } from 'vitest'
import { shootElement } from './camera'
import { SAMPLE_PACKS, signedInHub } from './hub'
import { captureDesktop, launch } from './setup'

test('captures the Language Packs window', async (context) => {
  const desktop = await captureDesktop(context)
  const hub = await signedInHub(context, desktop)
  await hub.publish('i18n')
  const app = await launch(desktop, hub.env)
  await app.settings('tools')
  await app.click('settings-language-packs-button')

  desktop.chooseFiles(join(SAMPLE_PACKS, 'i18n', 'i18n-packs-Japanese.json'))
  await app.click('language-packs-import-button')
  await app.shown('language-packs-import-feedback')
  // Importing chooses the pack; the screenshots are in English.
  await app.click('language-packs-select-builtin:en')
  await app.when('language-packs-tab-installed', 'to read English', (e) => e.label === 'Installed')
  // Opened again, the window has no message of what was just done.
  await app.click('language-packs-modal-close')
  await app.gone('language-packs-modal')
  await app.click('settings-language-packs-button')
  await shootElement(app, 'language-packs-installed', 'language-packs-modal')

  await app.click('language-packs-tab-hub')
  await app.click('language-packs-search-input')
  await app.type('ja')
  await app.shown('language-packs-search-button')
  await shootElement(app, 'language-packs-hub', 'language-packs-modal')
})
