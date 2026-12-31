// SPDX-License-Identifier: GPL-2.0-or-later
//
// A saved layout posted to the fake Hub from the Save tab, with the
// development tools' test account.

import { expect, test } from 'vitest'
import { fakeHubEnv, startFakeHub } from '../../scripts/fake-hub/server'
import { App } from '../helpers/app'
import { filesUnder, readJson, writeJson } from '../helpers/files'
import { desktopFor } from '../helpers/session'
import { until } from '../helpers/until'
import { join } from 'node:path'

const ACCOUNT = 'e2e-hub@example.com'

test('posts a saved layout to the Hub and records the post', async (context) => {
  const desktop = await desktopFor(context)
  const hub = await startFakeHub()
  context.onTestFinished(() => hub.close())
  const answer = await fetch(`${hub.url}/__control/users`, {
    method: 'POST',
    body: JSON.stringify({ email: ACCOUNT, displayName: 'E2E' }),
  })
  expect(answer.ok).toBe(true)
  writeJson(join(desktop.userData, 'config.json'), { hubEnabled: true })
  const app = await App.launch(desktop, { ...fakeHubEnv(hub.url), PIPETTE_HUB_TEST_ACCOUNT: ACCOUNT })
  await app.connect()
  await app.click('menu-button')
  await app.shown('overlay-data-panel')
  await app.click('layout-store-save-input')
  await app.type('Posted')
  await app.key('enter')
  const index = await until('the saved layout', () =>
    filesUnder(join(desktop.userData, 'sync', 'keyboards'), 'index.json').find((f) => f.includes('snapshots')),
  )
  const entry = (): { id: string; hubPostId?: string } => readJson<{ entries: [{ id: string }] }>(index).entries[0]
  await app.click(`layout-store-hub-upload-${entry().id}`)
  await app.click('upload-confirm-submit')
  await until('the post on the Hub', () => hub.state.posts.some((post) => post.title === 'Posted'))
  await until('the post recorded', () => entry().hubPostId !== undefined)
  expect(await app.quit()).toBe(0)
})
