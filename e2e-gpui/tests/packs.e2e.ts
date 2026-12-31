// SPDX-License-Identifier: GPL-2.0-or-later
//
// A language pack imported through the file dialog, chosen, and still in use
// after a restart.

import { join } from 'node:path'
import { expect, test } from 'vitest'
import { App } from '../helpers/app'
import { readJson } from '../helpers/files'
import { desktopFor } from '../helpers/session'
import { until } from '../helpers/until'

const PACK = join(import.meta.dirname, '..', '..', 'sample-packs', 'i18n', 'i18n-packs-Japanese.json')

test('imports a language pack and keeps using it after a restart', async (context) => {
  const desktop = await desktopFor(context)
  let app = await App.launch(desktop)
  await app.settings('tools')
  await app.click('settings-language-packs-button')
  desktop.chooseFiles(PACK)
  await app.click('language-packs-import-button')
  const id = await until('the imported pack', () => {
    const index = readJson<{ metas: Array<{ id: string; name: string }> }>(desktop.userData, 'sync', 'i18n', 'index.json')
    return index.metas.find((meta) => meta.name === 'Japanese')?.id
  })
  await app.click(`language-packs-select-${id}`)
  await until('the language', () => readJson(desktop.userData, 'config.json').language === `pack:${id}`)
  expect(await app.quit()).toBe(0)

  app = await App.launch(desktop)
  expect(await app.label('settings-button')).toBe('設定')
  expect(await app.quit()).toBe(0)
})
