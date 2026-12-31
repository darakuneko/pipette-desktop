// SPDX-License-Identifier: GPL-2.0-or-later
//
// Cloud Sync between two data folders through the fake Drive: the first signs
// in, sets a password, changes a setting and quits at once, which uploads it;
// the second signs in with the same password and has the setting once it
// opens the keyboard.

import { expect, test, type TestContext } from 'vitest'
import { fakeDriveEnv, startFakeDrive, type FakeDrive } from '../../scripts/fake-drive/server'
import { App } from '../helpers/app'
import type { Desktop } from '../helpers/desktop'
import { keyboards, readJson } from '../helpers/files'
import { desktopFor } from '../helpers/session'
import { until } from '../helpers/until'

const PASSWORD = 'Tq7!vR2#mZp9$wLk4-e2e'

/** Signs in (the test is the browser), sets the password and turns Auto Sync
 *  on. */
async function setUpSync(desktop: Desktop, app: App): Promise<void> {
  await app.settings('data')
  await app.click('sync-sign-in')
  const address = await until('the sign-in page to be asked for', () => desktop.opened().at(-1))
  // The fake's page answers with a redirect to the app's own listener.
  const answer = await fetch(address)
  expect(answer.ok).toBe(true)
  // Signed in, and done with looking whether the Drive holds a password
  // already: the field is made anew by that look.
  await app.shown('sync-sign-out')
  await app.gone('sync-checking-remote')
  await app.click('sync-password-input')
  await app.type(PASSWORD)
  // The rating of the whole text, which Save waits for.
  await app.shown('sync-password-strength')
  await app.click('sync-password-save')
  await app.shown('sync-password-set')
  await app.click('sync-auto-on')
  await app.click('settings-close')
}

async function driveFor(context: TestContext): Promise<FakeDrive> {
  const drive = await startFakeDrive()
  context.onTestFinished(() => drive.close())
  return drive
}

test('uploads a change made right before the quit, and a second data folder gets it', async (context) => {
  const drive = await driveFor(context)
  const env = fakeDriveEnv(drive.url)
  const first = await desktopFor(context)
  let app = await App.launch(first, env)
  await setUpSync(first, app)
  await app.connect()
  await app.shown('auto-advance-status')
  await app.click('menu-button')
  await app.click('overlay-tabs-tab-tools')
  await app.toggle('auto-advance-row')
  await app.gone('auto-advance-status')
  // The setting is still to be written and sent: the quit does both.
  expect(await app.quit()).toBe(0)
  const [uid] = keyboards(first.userData)
  expect(drive.state.files.map((file) => file.name)).toContain(`keyboards_${uid}_settings.enc`)

  const second = await desktopFor(context)
  app = await App.launch(second, env)
  await setUpSync(second, app)
  await app.connect()
  await app.gone('auto-advance-status')
  const settings = readJson<{ autoAdvance: boolean }>(second.userData, 'sync', 'keyboards', uid, 'pipette_settings.json')
  expect(settings.autoAdvance).toBe(false)
  expect(await app.quit()).toBe(0)
})
