// SPDX-License-Identifier: GPL-2.0-or-later
//
// Pipette Hub, signed in to a fake Hub (hub.ts): the sync settings, the Hub
// links of favorites, and a saved keymap being uploaded.

import { test } from 'vitest'
import type { App } from '../helpers/app'
import { until } from '../helpers/until'
import { shootWindow } from './camera'
import { signedInHub } from './hub'
import { seedFavorites } from './seed'
import { captureDesktop, connectEditor, editConfig, launch, relaunch } from './setup'

/** The id of the one button whose id starts with `prefix`. */
function buttonStarting(app: App, prefix: string): Promise<string> {
  return until(`a button ${prefix}…`, async () =>
    (await app.findAll('role:button')).map((e) => e.path?.at(-1) ?? '').find((id) => id.startsWith(prefix)),
  )
}

test('captures the Hub screenshots', async (context) => {
  const desktop = await captureDesktop(context)
  const hub = await signedInHub(context, desktop)
  seedFavorites(desktop.userData, { 'doc-td-1': 'hub-td-001', 'doc-mc-1': 'hub-mc-001' })
  // The guide shows the Connect tab before any account is connected.
  editConfig(desktop, { hubEnabled: false })
  const signedOut = await launch(desktop)
  await signedOut.settings('data')
  await shootWindow(signedOut, 'hub-settings-data-sync')
  const app = await relaunch(signedOut, () => editConfig(desktop, { hubEnabled: true }), hub.env)

  await app.click('data-button')
  await app.click('nav-local')
  await app.click('nav-local-favorites')
  await app.click('nav-fav-tapDance')
  await app.shown('data-modal-fav-entry-label-doc-td-1')
  await shootWindow(app, 'hub-fav-data-modal')
  await app.click('data-modal-close')
  await app.gone('data-modal')

  await connectEditor(app)
  await app.click('picker-tab-tapDance')
  await app.click('td-tile-0')
  await app.shown('td-modal-close')
  await shootWindow(app, 'hub-fav-inline')
  await app.click('td-modal-close')
  await app.gone('td-modal-close')

  await app.click('picker-tab-basic')
  await app.click('menu-button')
  await app.click('layout-store-save-input')
  await app.type('Default')
  await shootWindow(app, 'hub-01-save-default')
  await app.click('layout-store-save-submit')
  const upload = await buttonStarting(app, 'layout-store-hub-upload-')
  await shootWindow(app, 'hub-03-upload-button')
  await app.click(upload)
  await app.shown('upload-confirm-submit')
  await shootWindow(app, 'hub-upload-confirm')
  await app.click('upload-confirm-submit')
  await buttonStarting(app, 'layout-store-hub-update-')
  await shootWindow(app, 'hub-04-uploaded')
})
