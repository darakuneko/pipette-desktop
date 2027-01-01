// SPDX-License-Identifier: GPL-2.0-or-later
//
// The captures of the Typing Test (seed-typing.ts): History, the test's
// patterns, Japanese input, the Data Source window, the recording windows,
// the completion screen and Weak Spot Training.

import type { App } from '../helpers/app'
import { focusWindow } from '../helpers/x11'
import { shootWindow } from './camera'
import {
  accuracyTrendRuns,
  seedCompletionText,
  seedDatasets,
  seedHiraganaList,
  seedHistory,
  seedRunLog,
  wordsRun,
  type Result,
} from './seed-typing'
import { clickThroughUnlock, connectEditor, relaunch, unlockIfAsked, xInput } from './setup'
import { pause } from './ui'

/** The test counts down before its words take keys. */
const COUNTDOWN_MS = 3_500
/** Between two keys of a typed text, which gives the run a speed a person
 *  could have. */
const KEY_MS = 60

export function seedTypingTest(userData: string): void {
  seedHistory(userData, accuracyTrendRuns())
  seedRunLog(userData)
  seedHiraganaList(userData)
  seedDatasets(userData)
}

/** From the device list into the virtual keyboard's Typing Test. */
export async function enterTypingTest(app: App): Promise<void> {
  await connectEditor(app)
  await focusWindow(app.desktop, app.pid)
  await clickThroughUnlock(app, 'typing-test-button')
  await app.shown('typing-words')
  await pause(COUNTDOWN_MS)
}

export async function captureHistory(app: App): Promise<void> {
  await shootWindow(app, 'typing-test-words-waiting')
  await app.click('typing-history-open')
  await app.shown('typing-history')
  await shootWindow(app, 'typing-test-history-results')
  // The latest run is the one with a keystroke log.
  await app.click('typing-history-timeline-0')
  await app.shown('typing-timeline')
  await shootWindow(app, 'typing-test-timeline')
  await app.click('typing-timeline-close')
  await app.click('typing-history-analysis')
  await shootWindow(app, 'typing-test-history-analysis')
  await app.click('typing-history-close')
  await app.gone('typing-history')
}

export async function capturePatterns(app: App): Promise<void> {
  await app.click('typing-pattern-1')
  await shootWindow(app, 'typing-test-time-mode')
  await app.click('typing-pattern-2')
  await shootWindow(app, 'typing-test-quote-mode')
  await app.click('typing-pattern-0')
  await app.click('typing-punctuation')
  await app.click('typing-numbers')
  await shootWindow(app, 'typing-test-words-options')
  await app.click('typing-punctuation')
  await app.click('typing-numbers')

  // One word typed wrong, whatever the words are.
  await app.click('typing-words')
  await app.type('the')
  await app.key('space')
  await app.shown('typing-restart')
  await shootWindow(app, 'typing-test-running')
  await app.click('typing-restart')
}

async function openDataSource(app: App, tab: 'existing' | 'tatoeba' | 'aozora' | 'import'): Promise<void> {
  if (!(await app.exists('typing-language-close'))) await app.click('typing-language')
  await app.click(`typing-language-tab-${tab}`)
}

/** Clicks a row of the Data Source window's list, which closes it. The rows
 *  count the section headings, and the downloaded lists come first. */
async function pickList(app: App, row: number, name: string): Promise<void> {
  await app.click(`typing-language-list-row-${row}`)
  await app.gone('typing-language-close')
  await app.when('typing-language', `to name ${name}`, (e) => e.label === name)
}

export async function captureJapaneseInput(app: App): Promise<void> {
  await app.click('typing-language')
  await shootWindow(app, 'typing-test-mode-monkeytype')
  await pickList(app, 2, 'japanese hiragana')

  await app.click('typing-japanese')
  await app.shown('typing-romaji')
  await shootWindow(app, 'typing-test-romaji-settings')
  await app.click('typing-romaji-close')
  await app.gone('typing-romaji')
  await app.click('typing-words')
  await app.type('dhina-')
  await shootWindow(app, 'typing-test-romaji')

  await app.click('typing-japanese')
  // The second input method is Kana.
  await app.click('typing-method-1')
  await app.click('typing-romaji-close')
  await app.gone('typing-romaji')
  await app.click('typing-words')
  await focusWindow(app.desktop, app.pid)
  // Kana input reads the keys' positions: W, [, Shift+E and U, as X keycodes.
  xInput(app.desktop, 'keys', '25', '34', '+26', '30')
  await shootWindow(app, 'typing-test-kana-input')
  await app.click('typing-restart')
  await openDataSource(app, 'existing')
  await pickList(app, 1, 'english')
}

export async function captureDataSources(app: App): Promise<void> {
  await openDataSource(app, 'tatoeba')
  await shootWindow(app, 'typing-test-mode-tatoeba')
  await openDataSource(app, 'aozora')
  await app.click('typing-language-search')
  await app.type('太宰')
  await shootWindow(app, 'typing-test-mode-aozora')
  await openDataSource(app, 'tatoeba')
  await pickList(app, 1, 'japanese')
  await shootWindow(app, 'typing-test-tatoeba-running')
  await openDataSource(app, 'import')
  await app.shown('typing-import')
  await shootWindow(app, 'typing-test-mode-import')
  await openDataSource(app, 'existing')
  await pickList(app, 1, 'english')
}

/** The Record window of the keymap screen and the consent it asks before the
 *  first recording. */
export async function captureRecording(app: App): Promise<void> {
  await app.click('typing-test-button')
  await app.shown('picker-tab-basic')
  await app.click('typing-record-button')
  await app.shown('typing-record')
  await shootWindow(app, 'typing-test-rec-tab')
  await app.click('typing-record-toggle')
  await app.shown('typing-consent')
  await shootWindow(app, 'typing-test-rec-consent')
  // The completion screen draws the keystroke timeline only with the consent
  // given. Accepting starts the recording, which is stopped again.
  await app.click('typing-consent-accept')
  await app.gone('typing-consent')
  await unlockIfAsked(app)
  await app.click('typing-record-toggle')
  await app.click('typing-record-close')
  await app.gone('typing-record')
}

async function typeSlowly(app: App, text: string): Promise<void> {
  for (const char of text) {
    if (char === ' ') await app.key('space')
    else await app.type(char)
    await pause(KEY_MS)
  }
}

/** The screen after a File Import text is typed to its end, with a mistake
 *  corrected and two left. */
export async function captureCompletion(app: App): Promise<void> {
  await clickThroughUnlock(app, 'typing-test-button')
  await app.shown('typing-words')
  await pause(COUNTDOWN_MS)
  // The imported texts are read when their tab opens.
  seedCompletionText(app.desktop.userData)
  await openDataSource(app, 'import')
  await app.click('typing-language-list-row-0')
  await app.gone('typing-language-close')
  await app.click('typing-words')
  await typeSlowly(app, 'teh')
  for (let i = 0; i < 3; i++) await app.key('backspace')
  await typeSlowly(app, 'the quick fox')
  await app.key('enter')
  await typeSlowly(app, 'jumps over dgos ')
  await app.shown('typing-result-name')
  await shootWindow(app, 'typing-test-completion-timeline')
}

/** Starts the app again with this History, and enters the Typing Test. */
async function withHistory(app: App, results: Result[]): Promise<App> {
  const next = await relaunch(app, () => seedHistory(app.desktop.userData, results))
  await enterTypingTest(next)
  return next
}

export async function captureWeakSpot(app: App): Promise<void> {
  // Three runs whose misses of one letter make it a weak spot.
  const missed = await withHistory(app, [
    wordsRun(3, 50, 10, { k: 25 }),
    wordsRun(2, 52, 10, { k: 22 }),
    wordsRun(1, 54, 10, { k: 18 }),
  ])
  await missed.click('typing-weak-spot')
  await missed.click('typing-weak-enable-toggle')
  await shootWindow(missed, 'typing-test-weak-spot-modal')
  await missed.click('typing-weak-close')
  await missed.gone('typing-weak')
  await shootWindow(missed, 'typing-test-weak-spot-toggle')

  const clean = await withHistory(missed, [wordsRun(1, 68, 0)])
  await shootWindow(clean, 'typing-test-weak-spot-hint')
}
