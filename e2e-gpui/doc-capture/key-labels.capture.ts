// SPDX-License-Identifier: GPL-2.0-or-later
//
// The Key Labels window: the installed labels, two downloaded from the Hub
// and one imported from a file, and a search on the Hub.

import { join } from 'node:path'
import { test } from 'vitest'
import type { App } from '../helpers/app'
import { until } from '../helpers/until'
import { shootElement } from './camera'
import { SAMPLE_PACKS, signedInHub } from './hub'
import { captureDesktop, launch } from './setup'

/** Replaces the Hub search with `text`. */
async function search(app: App, text: string): Promise<void> {
  await app.click('key-labels-search-input')
  await app.key('ctrl-a')
  await app.type(text)
}

/** Downloads the first result of a search for `name`. */
async function download(app: App, name: string): Promise<void> {
  await search(app, name)
  await app.click('key-labels-search-button')
  const button = await until(`a result for ${name}`, async () => {
    const buttons = await app.findAll('role:button')
    const results = buttons.map((e) => e.path?.at(-1) ?? '').filter((id) => id.startsWith('key-labels-download-'))
    // The list of an earlier search is longer or shorter while this one loads.
    return results.length > 0 ? results[0] : null
  })
  await app.click(button)
  await app.gone(button)
}

test('captures the Key Labels window', async (context) => {
  const desktop = await captureDesktop(context)
  const hub = await signedInHub(context, desktop)
  await hub.publish('key-labels')
  const app = await launch(desktop, hub.env)
  await app.settings('tools')
  await app.click('settings-key-labels-button')

  await app.click('key-labels-tab-hub')
  await download(app, 'Eucalyn')
  await download(app, 'Astarte')
  await app.click('key-labels-tab-installed')
  desktop.chooseFiles(join(SAMPLE_PACKS, 'key-labels', 'yamato.json'))
  await app.click('key-labels-import-button')
  await app.shown('key-labels-import-feedback')
  // Opened again, the window has no message of what was just done.
  await app.click('key-labels-modal-close')
  await app.gone('key-labels-modal')
  await app.click('settings-key-labels-button')
  await shootElement(app, 'key-labels-installed', 'key-labels-modal')

  await app.click('key-labels-tab-hub')
  await search(app, 'ja')
  await app.click('key-labels-search-button')
  await app.shown('key-labels-search-button')
  await shootElement(app, 'key-labels-hub', 'key-labels-modal')
})
