// SPDX-License-Identifier: GPL-2.0-or-later
//
// A typing test run to its saved result, and recording through to Analyze:
// what was typed right before the quit is on disk and counted at the next
// start.

import { expect, test } from 'vitest'
import { App } from '../helpers/app'
import { filesUnder, keyboards, readJson } from '../helpers/files'
import { desktopFor } from '../helpers/session'
import { until } from '../helpers/until'
import { focusWindow } from '../helpers/x11'
import { join } from 'node:path'

test('runs a typing test to a saved result', async (context) => {
  const desktop = await desktopFor(context)
  let app = await App.launch(desktop)
  await app.connect()
  // There is no window manager to give the window the keyboard: a test in a
  // window without it takes no keys.
  await focusWindow(desktop, app.pid)
  await app.click('typing-test-button')
  await app.unlock()
  await app.shown('typing-words')
  await app.click('typing-words-count-15')
  // The keys go to the test again after a click in the panel.
  await app.click('typing-words')
  // Any word ends at a space; a run of fifteen ends on the fifteenth.
  for (let word = 0; word < 15; word += 1) {
    await app.key('a')
    await app.key('space')
  }
  await app.shown('typing-timeline-hint')
  expect(await app.quit()).toBe(0)

  const [uid] = keyboards(desktop.userData)
  const settings = readJson<{ typingTestResults: Array<{ wordCount?: number }> }>(
    desktop.userData, 'sync', 'keyboards', uid, 'pipette_settings.json',
  )
  expect(settings.typingTestResults).toHaveLength(1)

  app = await App.launch(desktop)
  // The test was on screen at the quit: it comes back once unlocked.
  await app.unlock()
  await app.click('typing-history-open')
  await app.shown('typing-history-delete-0')
  expect(await app.quit()).toBe(0)
})

test('records typing, writes it at the quit and shows it in Analyze', async (context) => {
  const desktop = await desktopFor(context)
  let app = await App.launch(desktop)
  await app.connect()
  await app.click('typing-record-button')
  await app.click('typing-record-toggle')
  await app.click('typing-consent-accept')
  await app.unlock()
  await app.when('typing-record-toggle', 'to be on', (e) => e.checked === true)
  await app.click('typing-record-close')
  await app.gone('typing-record-modal')
  await app.tap([[1, 1], [1, 2], [2, 1], [1, 1], [1, 2], [2, 1], [1, 1], [1, 2], [2, 1], [1, 1]])
  // The minute is still open: only the quit writes it.
  expect(await app.quit()).toBe(0)
  const [uid] = keyboards(desktop.userData)
  const days = filesUnder(join(desktop.userData, 'sync', 'keyboards', uid, 'devices'), '.jsonl')
  expect(days.length).toBeGreaterThan(0)

  app = await App.launch(desktop)
  // REC stays on, and asks for the unlock again.
  await app.unlock()
  await app.click('status-analyze-button')
  await app.shown('analyze-page')
  const keystrokes = await until('the keystrokes of today', async () => {
    const label = (await app.find('analyze-stat-analyze.summary.today.keystrokesLabel'))?.label
    return label?.match(/: ([\d,]+)/)?.[1]
  })
  // The two keys of the unlock, still held when recording began, count too.
  const count = Number(keystrokes.replace(/,/g, ''))
  expect(count).toBeGreaterThanOrEqual(10)
  expect(count).toBeLessThanOrEqual(12)
  expect(await app.quit()).toBe(0)
})
