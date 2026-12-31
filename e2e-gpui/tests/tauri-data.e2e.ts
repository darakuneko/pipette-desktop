// SPDX-License-Identifier: GPL-2.0-or-later
//
// The data folder the Tauri app left (fixtures/tauri-data, made by
// tools/make-tauri-data-folder.e2e.ts): its language, theme, settings, saved
// layout, favorite and typing record are all there.

import { cpSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { basename, join } from 'node:path'
import { expect, test } from 'vitest'
import { App } from '../helpers/app'
import { filesUnder, keyboards, readJson } from '../helpers/files'
import { desktopFor } from '../helpers/session'
import { until } from '../helpers/until'

const FIXTURE = join(import.meta.dirname, '..', 'fixtures', 'tauri-data')

test('starts on the data folder of the Tauri app', async (context) => {
  const desktop = await desktopFor(context)
  cpSync(FIXTURE, desktop.userData, { recursive: true })
  // A first start names this machine; the recorded day is then given to it,
  // as it is on the machine that recorded it. The last keyboard is opened.
  let app = await App.launch(desktop)
  await app.keyboardShown()
  const state = join(desktop.userData, 'local', 'typing-analytics', 'sync_state.json')
  const machine = await until('this machine', () => readJson<{ my_device_id?: string }>(state).my_device_id)
  expect(await app.quit()).toBe(0)
  const [uid] = keyboards(desktop.userData)
  giveDayTo(join(desktop.userData, 'sync', 'keyboards', uid, 'devices'), machine)
  rmSync(state)
  rmSync(join(desktop.userData, 'local', 'typing-analytics.db'), { force: true })

  app = await App.launch(desktop)
  await app.keyboardShown()
  // The Japanese pack is in use.
  expect(await app.label('disconnect-button')).toBe('切断')
  expect((await app.shown('theme-select')).value).toBe('Catppuccin Mocha')
  // Auto Move was turned off for this keyboard.
  expect(await app.exists('auto-advance-status')).toBe(false)
  await app.click('menu-button')
  await app.shown('layout-store-list')
  const [, entry] = /layout-entry-label-(.+)/.exec(await firstLayout(desktop.userData, uid)) ?? []
  expect(await app.label(`layout-entry-label-${entry}`)).toContain('Tauri layout')
  await app.click('menu-button')
  const favorites = readJson<{ entries: Array<{ label: string }> }>(
    desktop.userData, 'sync', 'favorites', 'tapDance', 'index.json',
  )
  expect(favorites.entries.map((favorite) => favorite.label)).toEqual(['Tauri favorite'])
  await app.click('status-analyze-button')
  // The recorded keystrokes are counted.
  await until('the keystrokes of the last seven days', async () => {
    const label = (await app.find('analyze-stat-analyze.summary.weeklyReport.keystrokesLabel'))?.label
    return /\b120\b/.test(label ?? '')
  })
  await app.click('analyze-filter-chip')
  await app.shown('analyze-filter-modal')
  await app.click('analyze-filter-modal-close')
  expect(await app.quit()).toBe(0)
})

/** Gives the one recorded day under `devices` to `machine` and moves it to
 *  yesterday, so that it lies in the page's last seven days whenever this runs.
 *  Its rows are of noon (UTC) of the day its file is named after. */
function giveDayTo(devices: string, machine: string): void {
  const [recorded] = readdirSync(devices)
  const [file] = filesUnder(join(devices, recorded), '.jsonl')
  const noonOf = (day: string): number => Date.parse(`${day}T12:00:00.000Z`)
  const yesterday = new Date(Date.now() - 86_400_000).toISOString().slice(0, 10)
  const rows = readFileSync(file, 'utf8')
    .replaceAll(recorded, machine)
    .replaceAll(String(noonOf(basename(file, '.jsonl'))), String(noonOf(yesterday)))
  rmSync(join(devices, recorded), { recursive: true })
  mkdirSync(join(devices, machine))
  writeFileSync(join(devices, machine, `${yesterday}.jsonl`), rows)
}

async function firstLayout(userData: string, uid: string): Promise<string> {
  const index = readJson<{ entries: Array<{ id: string }> }>(userData, 'sync', 'keyboards', uid, 'snapshots', 'index.json')
  return `layout-entry-label-${index.entries[0].id}`
}
