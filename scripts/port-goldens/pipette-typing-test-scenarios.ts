// SPDX-License-Identifier: GPL-2.0-or-later
// The inputs of the whole runs of pipette-typing-test-runs.ts: word sources,
// keymap, scripted runs and the generator of random ones.

import { deserialize } from '../../src/shared/keycodes/keycodes'
import type { TypingTestConfig } from '../../src/renderer/typing-test/types'
import type { TypingTestResult } from '../../src/shared/types/pipette-settings'
import type { RunKeystrokeLog } from '../../src/shared/types/typing-run-log'
import type { Driver } from './pipette-typing-test-runs'

export interface Scenario {
  name: string
  seed: number
  config: TypingTestConfig
  language: string
  history?: TypingTestResult[]
  runLogs?: Record<string, RunKeystrokeLog>
  keyboard?: boolean
  consent?: boolean
  recording?: boolean
  saveUnnamed?: boolean
  tappingTerm?: number
  /** Words per measured line of the reading window. */
  lineWidth?: number
  run: (d: Driver) => Promise<void>
}

export const LANGUAGES: Record<string, { words: string[] }> = {
  short: { words: ['a', 'of', 'to', 'in', 'is', 'on', 'it', 'as', 'at', 'be'] },
  single: { words: ['solo'] },
  latin: { words: ['the', 'quick', 'brown', 'fox', 'jumps', 'over', 'lazy', 'dog', 'ß', 'éclair', '123', 'a.b,', 'x;'] },
  japanese_hiragana: {
    words: [
      'かんい', 'がっこう', 'きって', 'しんぶん', 'ちゃわん', 'じゅぎょう', 'こんや', 'ぱーてぃー',
      'でぃすく', 'ふぁん', 'まっちゃ', 'んう', 'っ', 'ん', 'きゃっぷ', 'ぢ', 'づ', 'を', 'ゐゑ',
      'ゔぁ', 'てんき。', 'え、', 'ほんと？', 'うん！', 'ろー', 'ょっと', 'いぃ', 'しょうゆ',
    ],
  },
  japanese_katakana: {
    words: ['コーヒー', 'パン', 'ヴァイオリン', 'ウィンドウ', 'ティッシュ', 'ヶ', 'ヮ', 'シェア', 'ロンドン', 'キャンプ'],
  },
}

export const TATOEBA: Record<string, { name: string; words: string[] }> = {
  english: { name: 'english', words: ['I am here.', 'You go now.', 'It is me.', 'We can do it.', 'So be it.', 'Go on.', 'Run!'] },
  japanese_hiragana: { name: 'japanese_hiragana', words: ['これは ほん です。', 'げんき ですか？', 'そう だね', 'いって きます！', 'またね', 'ねこ が いる。'] },
  french: { name: 'french', words: ['Il est là.', 'C’est bon.'] },
}

function textRecord(id: string, name: string, text: string, romajiCapable: boolean): unknown {
  return {
    meta: { id, name, filename: `${id}_1.json`, savedAt: '2026-01-01T00:00:00.000Z', updatedAt: '2026-01-01T00:00:00.000Z', romajiCapable },
    data: { name, text },
  }
}

export const FILE_IMPORTS: Record<string, unknown> = {
  code: textRecord('code', 'code.py', 'def f(x):\n    return x\n  # ok 𝄞', false),
  one: textRecord('one', 'One line', 'just one line', false),
  kana: textRecord('kana', 'かな', 'がっこう ぱん\nきょう は\nいい てんき。\nろーま', true),
  emoji: textRecord('emoji', 'Emoji', 'hi 😀x\n漢字 ok', false),
  'n-mid': textRecord('n-mid', 'ん', 'ほん かわ ぺん てら', true),
  'n-last': textRecord('n-last', 'ん', 'かわ ほん', true),
}

/** layer, row, col, keycode */
export function keymapEntries(): [number, number, number, number][] {
  const entries: [number, number, number, number][] = []
  const put = (layer: number, row: number, col: number, name: string): void => {
    entries.push([layer, row, col, deserialize(name)])
  }
  'abcdefghijklmnopqrstuvwxyz'.split('').forEach((c, i) => put(0, Math.floor(i / 10), i % 10, `KC_${c.toUpperCase()}`))
  const special = [
    'KC_SPACE', 'KC_ENTER', 'KC_BSPACE', 'KC_LSHIFT', 'MO(1)', 'LT1(KC_SPACE)', 'LSFT_T(KC_A)', 'LSFT(KC_B)',
    'LM1(MOD_LSFT)', 'LT2(KC_J)', 'KC_1', 'KC_DOT', 'KC_RO', 'KC_JYEN', 'KC_MINUS', 'KC_LBRACKET',
    'KC_QUOTE', 'KC_COMMA', 'KC_SLASH', 'KC_EQUAL', 'KC_NONUS_BSLASH',
  ]
  special.forEach((name, i) => put(0, 3 + Math.floor(i / 10), i % 10, name))
  put(1, 0, 0, 'KC_1')
  put(1, 0, 1, 'KC_TRNS')
  put(1, 3, 4, 'KC_NO')
  put(1, 3, 5, 'MO(2)')
  put(2, 0, 0, 'KC_DOT')
  put(2, 0, 1, 'KC_Z')
  return entries
}

/** The matrix position whose key types `char`, on layer 0. */
export function positionFor(key: string): [number, number] | undefined {
  const letter = 'abcdefghijklmnopqrstuvwxyz'.indexOf(key.toLowerCase())
  if (key.length === 1 && letter >= 0) return [Math.floor(letter / 10), letter % 10]
  const names = [' ', 'Enter', 'Backspace', 'Shift', '', '', '', '', '', '', '1', '.', 'ろ', '¥', '-', '[', "'", ',', '/', '=']
  const at = key === '' ? -1 : names.indexOf(key)
  return at >= 0 ? [3 + Math.floor(at / 10), at % 10] : undefined
}

export const CODE_POSITIONS: Record<string, [number, number]> = {
  IntlRo: [4, 2], IntlYen: [4, 3], Minus: [4, 4], BracketLeft: [4, 5], Quote: [4, 6], Comma: [4, 7], Slash: [4, 8], Equal: [4, 9],
  Backslash: [5, 0],
}

const RESULT_BASE = {
  wpm: 40, accuracy: 90, wordCount: 10, correctChars: 50, incorrectChars: 5, durationSeconds: 15,
}

export function history(language: string, flags: Partial<TypingTestResult>): TypingTestResult[] {
  const mistakes: Record<string, number>[] = [
    { a: 3, o: 1, '7': 4, '.': 5, A: 2 }, { a: 1, o: 2, t: 2 }, { 'が': 2, 'こ': 1, shi: 2, ka: 3 }, { n: 2, 'ん': 5 },
  ]
  return mistakes.map((m, i) => ({
    ...RESULT_BASE,
    date: new Date(Date.UTC(2025, 5, 14 - i * 9)).toISOString(),
    runId: `h${i}`,
    language,
    mode: 'words',
    mode2: 30,
    mistakes: m,
    ...flags,
  }))
}

/** A log with correct keystrokes of uneven rhythm for each word. */
export function runLog(runId: string, language: string, words: string[], slow: string): RunKeystrokeLog {
  let t = 0
  return {
    runId, uid: 'kb', startedAt: '2025-06-01T00:00:00.000Z', durationMs: 60_000, mode: 'words', language,
    words: words.map((display, index) => ({
      index, display, typed: display, correct: true,
      keystrokes: [...display].map((ch) => {
        t += slow.includes(ch) ? 900 : 100
        return { pressMs: t, releaseMs: t + 60, keycode: 4, row: 0, col: 0, expectedChar: ch, correct: true }
      }),
    })),
  }
}

export const SCRIPTED: Scenario[] = []

function scripted(s: Scenario): void {
  SCRIPTED.push(s)
}

const words = (wordCount: number, extra: Partial<TypingTestConfig> = {}): TypingTestConfig =>
  ({ mode: 'words', wordCount, punctuation: false, numbers: false, ...extra }) as TypingTestConfig

scripted({
  name: 'words-english-mistakes-and-log', seed: 1, config: words(6), language: 'english', keyboard: true, consent: true,
  lineWidth: 4,
  run: async (d) => {
    await d.restart()
    await d.key(' ')
    await d.key('Backspace')
    await d.correct(2, { matrix: true })
    await d.key('#')
    await d.key('Backspace', { advance: 40 })
    await d.key('#')
    await d.key('Backspace')
    await d.key('Enter')
    await d.key('　')
    await d.key('q', { ctrl: true })
    await d.key('@', { ctrl: true, alt: true })
    await d.key('q', { alt: true })
    await d.key('q', { meta: true })
    await d.key('Shift')
    await d.key('Dead')
    await d.key('Unidentified')
    await d.advance(2500)
    await d.typeAll({ matrix: true, noise: 0.15 })
    await d.key('a')
    await d.name('  My run  ')
  },
})

scripted({
  name: 'words-decorated', seed: 2, config: words(30, { punctuation: true, numbers: true }), language: 'english',
  run: async (d) => {
    await d.restart()
    for (let i = 0; i < 6; i++) await d.restart()
    await d.typeAll({ noise: 0.05 })
    await d.setLanguage('latin')
    await d.typeAll({ noise: 0.05 })
  },
})

scripted({
  name: 'words-single-and-fallback', seed: 3, config: words(3), language: 'english',
  run: async (d) => {
    await d.setLanguage('single')
    await d.typeAll({})
    await d.setLanguage('missing-language')
    await d.typeAll({ limit: 8 })
    await d.setLanguage('broken')
    await d.typeAll({ limit: 8 })
    await d.setFocus(false)
    await d.key('a')
    await d.setFocus(true)
    await d.restartWithCountdown()
    await d.key('a')
    await d.compositionStart()
    await d.advance(3000)
    await d.typeAll({ limit: 5 })
  },
})

scripted({
  name: 'time-direct', seed: 4, config: { mode: 'time', duration: 30, punctuation: false, numbers: false }, language: 'english',
  keyboard: true, consent: true, recording: true,
  run: async (d) => {
    await d.setLanguage('short')
    await d.advance(1500)
    await d.typeAll({ noise: 0.04, pace: 80, matrix: true })
    await d.key('a')
    await d.advance(2000)
    await d.restart()
    await d.correct(3, {})
    await d.advance(31_000)
  },
})

scripted({
  name: 'time-romaji-refill', seed: 5,
  config: { mode: 'time', duration: 120, punctuation: false, numbers: false, romaji: { caseStyle: 'capital' } },
  language: 'english',
  run: async (d) => {
    await d.setLanguage('japanese_hiragana')
    await d.typeAll({ pace: 60, noise: 0.03, limit: 900 })
  },
})

scripted({
  name: 'quote', seed: 6, config: { mode: 'quote', quoteLength: 'short' }, language: 'english',
  run: async (d) => {
    await d.restart()
    await d.typeAll({ noise: 0.05 })
    await d.setConfig({ mode: 'quote', quoteLength: 'medium' })
    await d.typeAll({ limit: 30 })
    await d.setConfig({ mode: 'quote', quoteLength: 'long' })
    await d.setConfig({ mode: 'quote', quoteLength: 'all' })
  },
})

scripted({
  name: 'file-import-lines-memory-ime', seed: 7, config: { mode: 'fileImport', textId: 'code' }, language: 'english',
  keyboard: true, consent: true,
  run: async (d) => {
    await d.restart()
    await d.key('Enter')
    await d.typeAll({ limit: 6 })
    await d.key(' ')
    await d.key('Enter')
    await d.pause()
    await d.key('a')
    await d.advance(5000)
    await d.resume(false)
    await d.key('a')
    await d.resume(true)
    await d.compositionStart()
    await d.compositionUpdate('か')
    await d.compositionEnd('か')
    await d.compositionStart()
    await d.compositionEnd('')
    await d.insert('é')
    await d.insert('😀')
    await d.insert('ab')
    await d.key('Backspace')
    await d.key('Backspace')
    await d.key('Backspace')
    await d.typeAll({ noise: 0.1 })
    await d.setConfig({ mode: 'fileImport', textId: 'one' })
    await d.typeAll({})
    await d.setConfig({ mode: 'fileImport', textId: 'emoji' })
    await d.key('h')
    await d.key('i')
    await d.key(' ')
    await d.compositionStart()
    await d.compositionEnd('😀')
    await d.key('Backspace')
    await d.key('x')
    await d.key('Enter')
    await d.typeAll({})
    await d.setConfig({ mode: 'fileImport', textId: 'gone' })
    await d.key('a')
    await d.restoreMissing('gone')
  },
})

scripted({
  name: 'file-import-romaji', seed: 8, config: { mode: 'fileImport', textId: 'kana' }, language: 'english',
  keyboard: true, consent: true, saveUnnamed: false,
  run: async (d) => {
    await d.restart()
    await d.typeAll({ limit: 10 })
    await d.compositionStart()
    await d.compositionEnd('かな')
    await d.typeAll({ noise: 0.2 })
    await d.name('   ')
    await d.name('kept')
    await d.setConfig({ mode: 'fileImport', textId: 'kana', romaji: { lineEndEnter: false, caseStyle: 'upper', guideLineCount: 0 } })
    await d.typeAll({ matrix: true })
    await d.name('kept too')
  },
})

scripted({
  name: 'file-import-kana', seed: 9,
  config: { mode: 'fileImport', textId: 'kana', romaji: { inputMethod: 'kana', guideLineCount: 3 } }, language: 'english',
  keyboard: true, consent: true,
  run: async (d) => {
    await d.restart()
    await d.key('Enter')
    await d.insert('a')
    await d.typeAll({ noise: 0.15, matrix: true })
    await d.setConfig({ mode: 'fileImport', textId: 'code', romaji: { inputMethod: 'kana' } })
    await d.typeAll({ limit: 12 })
  },
})

scripted({
  name: 'kana-words', seed: 10, config: words(12, { romaji: { inputMethod: 'kana' } }), language: 'english',
  keyboard: true, consent: true,
  run: async (d) => {
    await d.setLanguage('japanese_katakana')
    await d.key('1', { code: 'Digit1' })
    await d.key('\\', { code: 'Backslash' })
    await d.key('\\', { code: 'IntlRo' })
    await d.key('\\', { code: 'IntlYen', shift: true })
    await d.key('a', { code: '' })
    await d.key('a')
    await d.key(' ')
    await d.key('Backspace')
    await d.typeAll({ noise: 0.2, matrix: true })
    await d.setLanguage('japanese_hiragana')
    await d.typeAll({ noise: 0.1, shiftStuck: true, matrix: true })
  },
})

scripted({
  name: 'romaji-settings', seed: 11,
  config: words(20, { romaji: { guideStyles: ['kunrei', 'xSmall'], disabledStyles: ['c', 'q', 'w', 'v', 'f', 'ye', 'xn', 'nApos', 'digraph'], guideLineCount: 2 } }),
  language: 'english',
  run: async (d) => {
    await d.setLanguage('japanese_hiragana')
    await d.typeAll({ noise: 0.1 })
    await d.setConfig(words(20, { romaji: { guideStyles: ['lSmall', 'c', 'q'], disabledStyles: ['hepburn', 'xSmall', 'lSmall'] } }))
    await d.typeAll({ noise: 0.1 })
    await d.setConfig(words(20, { romajiInput: false }))
    await d.typeAll({ limit: 30 })
  },
})

scripted({
  name: 'tatoeba', seed: 12, config: { mode: 'tatoeba', language: 'english', pattern: 'lines', lineCount: 3, duration: 30 }, language: 'english',
  keyboard: true, consent: true,
  run: async (d) => {
    await d.restart()
    await d.typeAll({ noise: 0.05, matrix: true })
    await d.setConfig({ mode: 'tatoeba', language: 'japanese_hiragana', pattern: 'lines', lineCount: 10, duration: 30 })
    await d.typeAll({ noise: 0.05 })
    await d.setConfig({ mode: 'tatoeba', language: 'japanese_hiragana', pattern: 'time', lineCount: 3, duration: 60 })
    await d.typeAll({ pace: 60, limit: 500 })
    await d.advance(61_000)
    await d.setConfig({ mode: 'tatoeba', language: 'french', pattern: 'time', lineCount: 3, duration: 15 })
    await d.typeAll({ pace: 50, limit: 120 })
    await d.setConfig({ mode: 'tatoeba', language: 'missing', pattern: 'lines', lineCount: 3, duration: 15 })
    await d.key('a')
  },
})

scripted({
  name: 'weak-spot', seed: 13, config: words(25, { weakSpotTrainingMode: true }), language: 'english',
  history: [...history('latin', {}), ...history('japanese_hiragana', { romajiInput: true }), ...history('japanese_hiragana', { kanaInput: true })],
  runLogs: {
    h0: runLog('h0', 'latin', ['quick', 'brown', 'fox', 'quick', 'quick', 'quick', 'quick'], 'qu'),
    h1: runLog('h1', 'japanese_hiragana', Array<string>(20).fill('がっこう'), 'こ'),
  },
  run: async (d) => {
    await d.restart()
    await d.setLanguage('latin')
    await d.typeAll({ limit: 40 })
    await d.setConfig(words(25, { weakSpotTrainingMode: true, weakSpot: { biasRatio: 1, missThreshold: 1, missWindow: 'all' } }))
    await d.setConfig(words(25, { weakSpotTrainingMode: true, weakSpot: { decayHalfLifeDays: 7, minTimingSamples: 5, missWindow: 10 } }))
    await d.setConfig(words(25, { weakSpotTrainingMode: false, weakSpot: { decayHalfLifeDays: 7 } }))
    await d.setConfig(words(25, { weakSpot: { decayHalfLifeDays: 14 } }))
    await d.setConfig(words(25, { weakSpot: { decayHalfLifeDays: 14 } }))
    await d.setConfig(words(25, { weakSpotTrainingMode: true }))
    await d.setLanguage('japanese_hiragana')
    await d.typeAll({ limit: 40 })
    await d.setConfig(words(25, { weakSpotTrainingMode: true, weakSpot: { minTimingSamples: 5, missThreshold: 3 }, romaji: { inputMethod: 'kana' } }))
    await d.setConfig(words(25, { weakSpotTrainingMode: true, romajiInput: false, weakSpot: { minTimingSamples: 5 } }))
    await d.setLanguage('english')
  },
})

scripted({
  name: 'matrix', seed: 14, config: words(30), language: 'english', keyboard: true, consent: true, recording: true, tappingTerm: 150,
  run: async (d) => {
    await d.restart()
    const frame = (keys: [number, number][], advance = 20, ambient = false) => d.frame(keys, { advance, ambient })
    await frame([])
    await frame([[0, 0]])
    await frame([[0, 0], [0, 1]])
    await frame([[0, 1]], 10)
    await frame([], 500)
    await frame([[3, 4]])
    await frame([[3, 4], [0, 0]])
    await frame([[3, 4], [0, 0], [0, 1]])
    await frame([])
    await frame([[3, 5]])
    await frame([[3, 5], [1, 1]])
    await frame([[3, 5], [1, 1]], 160)
    await frame([[1, 1]])
    await frame([])
    await frame([[3, 6]])
    await frame([[3, 6], [1, 2]])
    await frame([[1, 2]])
    await frame([], 20)
    await frame([[4, 9]])
    await frame([[4, 9], [3, 8], [3, 9]])
    await d.setBaseLayer(1)
    await frame([[0, 0], [0, 1], [3, 4]], 20, true)
    await d.setBaseLayer(0)
    await frame([], 20)
    await frame([[3, 5]])
    await d.advance(400)
    await frame([])
    await frame([[3, 6]])
    await frame([[3, 6]], 1500)
    await frame([])
    await frame([[0, 2]], 400)
    await frame([[0, 2], [0, 3]], 20)
    await frame([], 100)
    await d.correct(10, { matrix: true, rollover: true })
    await d.typeAll({ matrix: true, rollover: true, noise: 0.1 })
    await d.reset()
  },
})

scripted({
  name: 'matrix-long-tapping-term', seed: 15, config: words(10), language: 'english', keyboard: true, consent: false, recording: true,
  tappingTerm: 3000,
  run: async (d) => {
    await d.restart()
    await d.frame([[3, 5]], {})
    await d.frame([[3, 5], [0, 0]], {})
    await d.frame([[3, 5]], {})
    await d.advance(1200)
    await d.frame([], {})
    await d.frame([[3, 6]], {})
    await d.frame([], { advance: 100 })
    await d.frame([[3, 9]], {})
    await d.reset()
    await d.correct(4, { matrix: true })
  },
})

/** Random runs over every mode and input method. */
// Words typed cleanly, each press seen, for the intervals Weak Spot reads.
scripted({
  name: 'direct-timing', seed: 21, config: words(8), language: 'english', keyboard: true, consent: true,
  run: async (d) => {
    await d.restart()
    await d.typeAll({ matrix: true, pace: 130 })
  },
})

/** Each key with its press, which the poll sees just after the window does. */
async function typeWithPresses(d: Driver, keys: string): Promise<void> {
  for (const key of keys) {
    await d.key(key, { advance: 100 })
    await d.frame([positionFor(key)!], { advance: 10 })
    await d.frame([], { advance: 30 })
  }
}

// A final ん typed with one "n": what the next word's first key, a wrong key,
// a pause and the end of the run do while it waits.
function singleN(name: string, seed: number, textId: string, run: (d: Driver) => Promise<void>): void {
  scripted({
    name, seed, config: { mode: 'fileImport', textId }, language: 'english', keyboard: true, consent: true,
    run: async (d) => {
      await d.restart()
      await run(d)
    },
  })
}

singleN('single-n-next-word', 22, 'n-mid', (d) => typeWithPresses(d, 'honkawapentera'))
// "q" while ほん waits is a mistake of か; "z" while ぺん waits is one of て,
// and stays there when a second "n" follows.
singleN('single-n-wrong-key', 23, 'n-mid', (d) => typeWithPresses(d, 'honqkawapenzntera'))
singleN('single-n-pause', 24, 'n-mid', async (d) => {
  await typeWithPresses(d, 'hon')
  await d.pause()
  await d.advance(2000)
  await d.resume(true)
  await typeWithPresses(d, 'kawapentera')
})
// The poll sees the press of the finishing "n" first, so that the log has it.
singleN('single-n-last-word', 25, 'n-last', async (d) => {
  await typeWithPresses(d, 'kawaho')
  await d.frame([positionFor('n')!], { advance: 100 })
  await d.key('n', { advance: 10 })
  await d.frame([], { advance: 30 })
})

export function randomScenarios(): Scenario[] {
  const setups: [string, TypingTestConfig, string][] = [
    ['direct-words', words(8), 'latin'],
    ['direct-time', { mode: 'time', duration: 20, punctuation: true, numbers: true }, 'short'],
    ['direct-file', { mode: 'fileImport', textId: 'code' }, 'english'],
    ['direct-tatoeba', { mode: 'tatoeba', language: 'english', pattern: 'lines', lineCount: 3, duration: 20 }, 'english'],
    ['romaji-words', words(14, { punctuation: false }), 'japanese_hiragana'],
    ['romaji-time', { mode: 'time', duration: 20, punctuation: false, numbers: false }, 'japanese_katakana'],
    ['romaji-tatoeba', { mode: 'tatoeba', language: 'japanese_hiragana', pattern: 'time', lineCount: 3, duration: 20 }, 'english'],
    ['kana-words', words(14, { romaji: { inputMethod: 'kana' } }), 'japanese_hiragana'],
    ['kana-file', { mode: 'fileImport', textId: 'kana', romaji: { inputMethod: 'kana', lineEndEnter: false } }, 'english'],
    ['quote-words', { mode: 'quote', quoteLength: 'short' }, 'english'],
  ]
  return setups.flatMap(([kind, config, language], i) => [0, 1].map((n): Scenario => ({
    name: `random-${kind}-${n}`,
    seed: 1000 + i * 10 + n,
    config,
    language: 'english',
    keyboard: true,
    consent: true,
    recording: n === 1,
    saveUnnamed: n === 0,
    lineWidth: 3,
    run: async (d) => {
      if (language === 'english') await d.restart()
      else await d.setLanguage(language)
      await d.random(220)
      await d.typeAll({ noise: 0.1, matrix: true, limit: 80 })
    },
  })))
}
