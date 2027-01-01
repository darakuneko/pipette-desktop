// SPDX-License-Identifier: GPL-2.0-or-later
//
// The data the Typing Test screenshots show, written into the userData
// directory while the app is stopped: History runs of the virtual keyboard
// with the keystroke log of one of them, a downloaded hiragana word list, a
// File Import text, and the Tatoeba and Aozora Bunko datasets, so that no
// list is fetched.

import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { writeJson } from '../helpers/files'
import { VIRTUAL_UID } from './setup'

const HOUR_MS = 3_600_000
const DAY_MS = 24 * HOUR_MS
/** The seeded run the Keystroke Timeline opens on. */
export const TIMELINE_RUN_ID = 'doc-capture-timeline-run'

export type Result = Record<string, unknown>

/** Writes the virtual keyboard's settings with these History runs. The other
 *  fields make the file a complete one, which the app keeps. */
export function seedHistory(userData: string, results: Result[]): void {
  writeJson(join(userData, 'sync', 'keyboards', VIRTUAL_UID, 'pipette_settings.json'), {
    _rev: 1,
    keyboardLayout: 'qwerty',
    autoAdvance: true,
    layerNames: [],
    typingTestResults: results,
  })
}

/** Three runs of one condition with rising accuracy, each with its error
 *  classes, for the History charts; the latest one has a keystroke log. */
export function accuracyTrendRuns(): Result[] {
  // [days ago, wpm, accuracy, correct, incorrect]
  const runs = [
    [6, 58, 88, 145, 20],
    [3, 64, 92, 148, 13],
    [1, 71, 96, 154, 6],
  ]
  return runs.map(([daysAgo, wpm, accuracy, correctChars, incorrectChars], i) => {
    const errorTargetChars = correctChars + incorrectChars
    return {
      date: new Date(Date.now() - daysAgo * DAY_MS).toISOString(),
      runId: i === runs.length - 1 ? TIMELINE_RUN_ID : undefined,
      wpm,
      accuracy,
      wordCount: 30,
      correctChars,
      incorrectChars,
      durationSeconds: 24,
      mode: 'words',
      mode2: 30,
      language: 'english',
      punctuation: false,
      numbers: false,
      errorSubstitutions: Math.round(errorTargetChars * 0.018),
      errorOmissions: Math.round(errorTargetChars * 0.009),
      errorInsertions: Math.round(errorTargetChars * 0.006),
      errorTargetChars,
    }
  })
}

/** A run of the Weak Spot Training conditions, with its missed characters. */
export function wordsRun(hoursAgo: number, wpm: number, incorrectChars: number, mistakes?: Record<string, number>): Result {
  return {
    date: new Date(Date.now() - hoursAgo * HOUR_MS).toISOString(),
    wpm,
    accuracy: 100 - incorrectChars,
    wordCount: 20,
    correctChars: 100 - incorrectChars,
    incorrectChars,
    durationSeconds: 20,
    mode: 'words',
    mode2: 20,
    language: 'english',
    punctuation: false,
    numbers: false,
    mistakes,
  }
}

/** The keystrokes of the timeline run: three words on two lines, with a pause
 *  inside the first line, an overlapped key, and a pause into the second. */
export function seedRunLog(userData: string): void {
  const dir = join(userData, 'sync', 'keyboards', VIRTUAL_UID, 'runs')
  const filename = `${TIMELINE_RUN_ID}.json`
  const startedAt = new Date(Date.now() - DAY_MS).toISOString()
  // [press, release, matrix row, column, expected, correct, overlapped]
  type Key = [number, number, number, number, string, boolean, boolean?]
  const word = (index: number, display: string, typed: string, keys: Key[]) => ({
    index,
    display,
    typed,
    correct: display === typed,
    keystrokes: keys.map(([pressMs, releaseMs, row, col, expectedChar, correct, overlapped]) => ({
      pressMs,
      releaseMs,
      keycode: 0,
      row,
      col,
      correct,
      overlapped,
      expectedChar,
    })),
  })
  writeJson(join(dir, filename), {
    runId: TIMELINE_RUN_ID,
    uid: VIRTUAL_UID,
    startedAt,
    durationMs: 3200,
    mode: 'words',
    language: 'english',
    // The first line ends after the second word.
    lineBreaks: [1],
    words: [
      word(0, 'the', 'the', [
        [0, 90, 0, 0, 't', true, false],
        [120, 210, 0, 1, 'h', true, false],
        [240, 330, 0, 2, 'e', true, false],
      ]),
      word(1, 'quick', 'qiuck', [
        [1800, 1880, 1, 0, 'q', true],
        [1900, 2010, 1, 1, 'u', false],
        [1990, 2080, 1, 2, 'i', false, true],
      ]),
      word(2, 'fox', 'fox', [
        [2500, 2580, 2, 0, 'f', true, false],
        [2610, 2690, 2, 1, 'o', true, false],
        [2720, 2800, 2, 2, 'x', true, false],
      ]),
    ],
  })
  writeJson(join(dir, 'index.json'), {
    uid: VIRTUAL_UID,
    entries: [{ id: TIMELINE_RUN_ID, startedAt, filename, savedAt: new Date().toISOString() }],
  })
}

/** The one word of the seeded hiragana list, which has several romaji
 *  spellings and a long vowel mark. */
const ROMAJI_WORD = 'でぃなーにいく'

export function seedHiraganaList(userData: string): void {
  writeJson(join(userData, 'local', 'downloads', 'languages', 'monkeytype', 'japanese_hiragana.json'), {
    name: 'japanese_hiragana',
    words: [ROMAJI_WORD],
  })
}

export const COMPLETION_TEXT_ID = 'doc-capture-completion-demo'

/** A File Import text of two short lines. */
export function seedCompletionText(userData: string): void {
  const dir = join(userData, 'sync', 'typing-test-texts')
  const filename = `${COMPLETION_TEXT_ID}.json`
  const now = new Date().toISOString()
  const meta = { id: COMPLETION_TEXT_ID, name: 'Completion Demo', wordCount: 6, lineCount: 2, filename }
  writeJson(join(dir, 'index.json'), { entries: [{ ...meta, savedAt: now, updatedAt: now }] })
  writeJson(join(dir, filename), { name: meta.name, text: 'the quick fox\njumps over dogs' })
}

const TATOEBA_JAPANESE = JSON.stringify({
  name: 'japanese',
  words: [
    'きょうはいいてんきですね。',
    'わたしはねこがすきです。',
    'あしたはやくおきます。',
    'このほんはとてもおもしろい。',
    'えきまであるいていきましょう。',
    'まどをあけてもいいですか。',
    'なつやすみにうみへいきたい。',
    'おちゃをいっぱいください。',
  ],
})

/** The Tatoeba and Aozora Bunko datasets, as the Hub's updates leave them,
 *  with the Japanese Tatoeba list downloaded. Nothing is fetched from their
 *  address. */
export function seedDatasets(userData: string): void {
  const base = 'https://doc-capture.invalid/downloads'
  const languages = (entries: Array<[string, number, number]>) =>
    entries.map(([name, wordCount, fileSize]) => ({ name, wordCount, rightToLeft: false, fileSize }))
  const works: Array<[string, string, string]> = [
    ['走れメロス', '太宰治', 'だざいおさむ'],
    ['人間失格', '太宰治', 'だざいおさむ'],
    ['斜陽', '太宰治', 'だざいおさむ'],
    ['富嶽百景', '太宰治', 'だざいおさむ'],
    ['こころ', '夏目漱石', 'なつめそうせき'],
    ['坊っちゃん', '夏目漱石', 'なつめそうせき'],
    ['羅生門', '芥川竜之介', 'あくたがわりゅうのすけ'],
    ['銀河鉄道の夜', '宮沢賢治', 'みやざわけんじ'],
  ]
  writeJson(join(userData, 'local', 'typing-test-dataset.json'), {
    tatoeba: {
      version: 'doc-capture-tatoeba',
      downloadUrlBase: `${base}/tatoeba`,
      model: 'pack',
      languages: languages([
        ['japanese', 8, Buffer.byteLength(TATOEBA_JAPANESE)],
        ['english', 1000, 52_000],
        ['french', 1000, 61_000],
        ['german', 1000, 63_000],
        ['spanish', 1000, 58_000],
      ]),
    },
    aozora: {
      version: 'doc-capture-aozora',
      downloadUrlBase: `${base}/aozora`,
      model: 'catalog',
      languages: works.map(([title, author, authorKana], i) => ({
        name: `${String(i).padStart(6, '0')}/files/doc-${i}.zip`,
        title,
        author,
        authorKana,
        wordCount: 3000,
        rightToLeft: false,
        fileSize: 20_000,
      })),
    },
  })
  const dir = join(userData, 'local', 'downloads', 'languages', 'tatoeba')
  mkdirSync(dir, { recursive: true })
  writeFileSync(join(dir, 'japanese.json'), TATOEBA_JAPANESE)
}
