// SPDX-License-Identifier: GPL-2.0-or-later
//
// The startup notice, then the update of the fake update server: installed
// after the quit sequence (recorded in a file, as the development tools do),
// and a failed install told at the next start. An AppImage in a folder that
// cannot be written is told before any of that.

import { chmodSync, existsSync, mkdirSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { expect, test } from 'vitest'
import { fakeNotificationEnv, notice, startFakeNotification } from '../../scripts/fake-notification/server'
import { fakeUpdateEnv, startFakeUpdate } from '../../scripts/fake-update/server'
import { App, programPath } from '../helpers/app'
import { readJson } from '../helpers/files'
import { desktopFor } from '../helpers/session'

const DAY_MS = 86_400_000
const NEXT = '99.0.0'

test('shows the notice, then offers the update and installs it after the quit', async (context) => {
  const desktop = await desktopFor(context)
  const notices = await startFakeNotification()
  const updates = await startFakeUpdate()
  context.onTestFinished(async () => {
    await notices.close()
    await updates.close()
  })
  const published = new Date(Date.now() - DAY_MS).toISOString()
  notices.setNotifications([notice({ title: 'Notice for the test', publishedAt: published })])
  updates.setRelease({ version: NEXT })
  const record = join(desktop.root, 'installed.json')
  const env = {
    ...fakeNotificationEnv(notices.url),
    ...fakeUpdateEnv(updates.url),
    PIPETTE_DEV_UPDATER_FAKE_INSTALL: record,
  }

  let app = await App.launch(desktop, env)
  await app.shown('notification-modal')
  expect(await app.exists('update-modal-install')).toBe(false)
  await app.click('notification-modal-close')
  expect(await app.label('update-modal-message')).toContain(NEXT)
  await app.clickToEnd('update-modal-install')
  expect(await app.ended(60_000)).toBe(0)
  expect(readJson<{ version: string }>(record).version).toBe(NEXT)
  expect(app.log()).toContain('[quit] an update asked for the quit')

  // The notice was seen; the update is offered again, and an install that
  // cannot write its record fails.
  app = await App.launch(desktop, { ...env, PIPETTE_DEV_UPDATER_FAKE_INSTALL: join(desktop.root, 'none', 'x') })
  await app.clickToEnd('update-modal-install')
  expect(await app.ended(60_000)).toBe(0)
  expect(existsSync(join(desktop.userData, 'local', 'update-failed.json'))).toBe(true)

  app = await App.launch(desktop, env)
  await app.shown('update-modal-error')
  expect(await app.exists('notification-modal')).toBe(false)
  expect(existsSync(join(desktop.userData, 'local', 'update-failed.json'))).toBe(false)
  expect(await app.quit()).toBe(0)
})

test('tells at once that the AppImage cannot be replaced, and stays', async (context) => {
  const desktop = await desktopFor(context)
  const updates = await startFakeUpdate()
  const folder = join(desktop.root, 'apps')
  context.onTestFinished(async () => {
    chmodSync(folder, 0o755)
    await updates.close()
  })
  updates.setRelease({ version: NEXT })
  mkdirSync(folder)
  writeFileSync(join(folder, 'Pipette.AppImage'), 'the installed image')
  chmodSync(folder, 0o555)
  // As the AppImage runtime starts it: the program lies in APPDIR.
  const app = await App.launch(desktop, {
    ...fakeUpdateEnv(updates.url),
    APPIMAGE: join(folder, 'Pipette.AppImage'),
    APPDIR: dirname(programPath()),
  })
  await app.click('update-modal-install')
  await app.shown('update-modal-error')
  expect(await app.exists('update-modal-release-link')).toBe(true)
  expect(updates.requests.filter((request) => request.path.startsWith('/download/'))).toEqual([])
  expect(app.log()).not.toContain('asked for the quit')
  expect(await app.quit()).toBe(0)
})
