// SPDX-License-Identifier: GPL-2.0-or-later
//
// The update notice and Settings' update check, against a fake update server
// that offers the next patch release.

import { join } from 'node:path'
import { test } from 'vitest'
import { fakeUpdateEnv, startFakeUpdate } from '../../scripts/fake-update/server'
import { App } from '../helpers/app'
import { readJson } from '../helpers/files'
import { shootElement } from './camera'
import { captureDesktop } from './setup'

function nextPatch(): string {
  const { version } = readJson(join(import.meta.dirname, '..', '..', 'package.json')) as { version: string }
  const [major, minor, patch] = version.split('-')[0].split('.').map(Number)
  return `${major}.${minor}.${patch + 1}`
}

test('captures the update notice and the update check', async (context) => {
  const desktop = await captureDesktop(context)
  const server = await startFakeUpdate()
  context.onTestFinished(() => server.close())
  server.setRelease({ version: nextPatch() })
  // Not setup.ts's launch: the notice dims the window it checks the theme on.
  const app = await App.launch(desktop, fakeUpdateEnv(server.url))

  await app.shown('update-modal-message')
  await shootElement(app, 'update-modal', 'update-modal')
  await app.click('update-modal-later')
  await app.gone('update-modal')

  await app.settings('about')
  await app.click('about-update-check')
  await app.shown('about-update-open')
  await shootElement(app, 'about-update-check', 'settings-modal')
})
