// SPDX-License-Identifier: GPL-2.0-or-later
//
// An end the system asks for, with no quit request before it, straight after a
// rename: the quit sequence holds the window's thread while it waits, and the
// write still runs. The write is held on its reads of the list, put in place
// as a named pipe, until the app is in its quit sequence.

import { execFileSync } from 'node:child_process'
import { closeSync, constants, existsSync, openSync, readFileSync, rmSync, statSync, writeSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type TestContext } from 'vitest'
import { App } from '../helpers/app'
import { keyboards, readJson } from '../helpers/files'
import { desktopFor } from '../helpers/session'
import { until } from '../helpers/until'

const PACK = join(import.meta.dirname, '..', '..', 'sample-packs', 'i18n', 'i18n-packs-Japanese.json')

/** Answers each read of the pipe at `list` with `content`, for as long as it is
 *  a pipe. */
async function answerReads(list: string, content: Buffer): Promise<void> {
  while (statSync(list).isFIFO()) {
    try {
      const fd = openSync(list, constants.O_WRONLY | constants.O_NONBLOCK)
      try {
        writeSync(fd, content)
      } finally {
        closeSync(fd)
      }
    } catch (err) {
      // No one is reading yet.
      if ((err as NodeJS.ErrnoException).code !== 'ENXIO') throw err
    }
    // Long enough for the reader to reach the end of what it was given.
    await new Promise((done) => setTimeout(done, 100))
  }
}

/** Types `name` into the rename that is open, ends the app as the system does,
 *  and lets the write read `list` only once the app waits for it. */
async function renameAndEnd(context: TestContext, app: App, list: string, name: string): Promise<void> {
  const content = readFileSync(list)
  await app.key('ctrl-a')
  await app.type(name)
  rmSync(list)
  execFileSync('mkfifo', [list])
  // Still a pipe after a failure: removed, which ends the answering.
  context.onTestFinished(() => {
    if (existsSync(list) && statSync(list).isFIFO()) rmSync(list)
  })
  await app.key('enter')
  await app.endBySystem()
  await until('the quit sequence', () => app.log().includes('ending without a quit request'))
  const answered = answerReads(list, content).catch((err: unknown) => {
    // The test removed the pipe.
    if ((err as NodeJS.ErrnoException).code !== 'ENOENT') throw err
  })
  expect(await app.ended(60_000)).toBe(0)
  expect(app.log()).not.toContain('not written in time')
  expect(statSync(list).isFIFO(), 'the list was not written').toBe(false)
  await answered
  expect(readFileSync(list, 'utf8')).toContain(name)
}

test('keeps a layout renamed as the system ends the app', async (context) => {
  const desktop = await desktopFor(context)
  const app = await App.launch(desktop)
  await app.connect()
  await app.click('menu-button')
  await app.shown('overlay-data-panel')
  await app.click('layout-store-save-input')
  await app.type('before')
  await app.key('enter')
  await app.shown('layout-store-list')
  const [uid] = keyboards(desktop.userData)
  const list = join(desktop.userData, 'sync', 'keyboards', uid, 'snapshots', 'index.json')
  const { entries } = readJson<{ entries: [{ id: string }] }>(list)
  await app.click(`layout-entry-label-${entries[0].id}`)
  await renameAndEnd(context, app, list, 'layout renamed')
})

test('keeps a favorite renamed as the system ends the app', async (context) => {
  const desktop = await desktopFor(context)
  const app = await App.launch(desktop)
  await app.connect()
  await app.click('picker-tab-tapDance')
  await app.click('td-tile-0')
  await app.shown('favorite-store-content')
  await app.click('favorite-store-save-input')
  await app.type('before')
  await app.click('favorite-store-save-submit')
  const list = join(desktop.userData, 'sync', 'favorites', 'tapDance', 'index.json')
  const id = await until('the favorite', () => readJson<{ entries: Array<{ id: string }> }>(list).entries[0]?.id)
  await app.click(`favorite-label-${id}`)
  await renameAndEnd(context, app, list, 'favorite renamed')
})

test('keeps a language pack renamed as the system ends the app', async (context) => {
  const desktop = await desktopFor(context)
  const app = await App.launch(desktop)
  await app.settings('tools')
  await app.click('settings-language-packs-button')
  desktop.chooseFiles(PACK)
  await app.click('language-packs-import-button')
  const list = join(desktop.userData, 'sync', 'i18n', 'index.json')
  const id = await until('the imported pack', () =>
    readJson<{ metas: Array<{ id: string; name: string }> }>(list).metas.find((meta) => meta.name === 'Japanese')?.id,
  )
  await app.click(`language-packs-name-${id}`)
  await renameAndEnd(context, app, list, 'pack renamed')
})
