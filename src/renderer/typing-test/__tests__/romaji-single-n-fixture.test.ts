// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom
//
// Writes and checks fixtures/romaji-single-n.json: how romaji judging treats
// a word-final ん, keystroke by keystroke, so that another implementation of
// the engine can be tested against the same cases. Regenerate it with
//
//   UPDATE_FIXTURES=1 npx vitest run src/renderer/typing-test/__tests__/romaji-single-n-fixture.test.ts
//
// Each case starts a run of `words` (`lineBreaks` are the indices that end a
// line) with language japanese_hiragana and types `keys`; "Enter" is one key.
// `refillWord` is the only word of the language, so a time-bounded run that
// runs low appends it 60 times (a tatoeba run is never extended here). `guideWords` is the guide spelling of every
// word at the start, repeated on a step that lengthens the run. A wrong key is a mistake of the kana expected then: while
// ん waits, the next word's first kana if its first key can confirm ん.
// `start` is the state before any key, and each entry of
// `steps` the state after its `key`:
//   wordIndex, input      current word and the keystrokes accepted for it
//   correct, incorrect    keystroke counts
//   mistakes              mistyped kana segments
//   guide                 the current word's typed and remaining guide, and
//                         nextWordDue when the next word's first character is
//                         what to type; null once nothing is left
//   expected              the character the guide asks for next
//   finished
//   keystroke             what `key` itself was judged as (not on `start`):
//                         its word, expected character and mistake key

import { describe, it, expect, vi, beforeAll, afterAll } from 'vitest'
import { readFileSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { freshState, type TypingTestState } from '../run-state'
import { processRomajiKeyEvent, buildRomajiGuideProgress, buildRomajiWordsTable } from '../romaji-input'
import { deriveExpectedChar, deriveMistakeKey, stateForKeystroke } from '../expected-char'
import { clearLanguageCache, getLanguageData } from '../word-generator'
import type { TypingTestConfig, RomajiDetailSettings } from '../types'

const LANGUAGE = 'japanese_hiragana'
const REFILL_WORD = 'ほん'
const FIXTURE = resolve(__dirname, 'fixtures/romaji-single-n.json')

interface CaseInput {
  name: string
  config: TypingTestConfig
  words: string[]
  lineBreaks?: number[]
  keys: string[]
}

type Romaji = RomajiDetailSettings

const words = (romaji?: Romaji): TypingTestConfig =>
  ({ mode: 'words', wordCount: 10, punctuation: false, numbers: false, romaji })
const time: TypingTestConfig = { mode: 'time', duration: 60, punctuation: false, numbers: false }
const weakSpot: TypingTestConfig = { mode: 'words', wordCount: 10, punctuation: false, numbers: false, weakSpotTrainingMode: true }
const text = (romaji?: Romaji): TypingTestConfig => ({ mode: 'fileImport', textId: 't', romaji })
const tatoeba = (pattern: 'lines' | 'time', romaji?: Romaji): TypingTestConfig =>
  ({ mode: 'tatoeba', language: LANGUAGE, pattern, lineCount: 5, duration: 60, romaji })

function c(name: string, config: TypingTestConfig, wordList: string[], keys: string, extra: { lineBreaks?: number[]; enterAfter?: number[] } = {}): CaseInput {
  const list = [...keys]
  // Enter keys, by the number of characters typed before each.
  for (const [offset, at] of (extra.enterAfter ?? []).entries()) list.splice(at + offset, 0, 'Enter')
  return { name, config, words: wordList, ...(extra.lineBreaks ? { lineBreaks: extra.lineBreaks } : {}), keys: list }
}

const CASES: CaseInput[] = [
  c('next word confirms: words', words(), ['ほん', 'かわ'], 'honkawa'),
  c('next word confirms: time with refill', time, ['ほん', 'ほん'], 'honhonhonh'),
  c('next word confirms: imported text, mid-line', text(), ['ほん', 'かわ'], 'honkawa'),
  c('next word confirms: tatoeba lines, mid-line', tatoeba('lines'), ['ほん', 'かわ'], 'honkawa'),
  c('next word confirms: weak spot training', weakSpot, ['ほん', 'かわ'], 'honkawa'),
  c('next word confirms: katakana', words(), ['パン', 'カバ'], 'pankaba'),
  c('next word confirms: a full stop that ends the run', words(), ['ほん', '。'], 'hon.'),
  c('next word confirms: a comma', words(), ['ほん', '、そう'], 'hon,sou'),
  c('next word confirms: wu spells a vowel kana', words(), ['ほん', 'うし'], 'honwusi'),
  c('next word confirms: a doubled consonant', words(), ['ほん', 'った'], 'hontta'),
  c('next word confirms: xn starts a word that begins with ん', words(), ['ほん', 'んだ'], 'honxnda'),
  c('next word confirms: two waiting words in a row', words(), ['ほん', 'ぺん', 'かわ'], 'honpenkawa'),
  c('next word confirms: a disabled spelling does not', words({ disabledStyles: ['c'] }), ['ほん', 'かわ'], 'honckawa'),
  c('next word confirms: a one-kana word ん', words(), ['ん', 'かわ'], 'nkawa'),

  c('nn: the second n stays with ん', words(), ['ほん', 'かわ'], 'honnkawa'),
  c('nn: before a na-row word', words(), ['ほん', 'なつ'], 'honnnatu'),
  c('nn: time mode', time, ['ほん', 'ほん'], 'honnhonn'),
  c('nn: the apostrophe confirms', words(), ['ほん', 'かわ'], 'hon\'kawa'),
  c('nn: xn confirms', words(), ['ほん', 'かわ'], 'hoxnkawa'),
  c('nn: the second n on the final word is not counted', words(), ['かわ', 'ほん'], 'kawahonn'),

  c('ambiguous: next word starts with a', words(), ['ほん', 'あめ'], 'honaname'),
  c('ambiguous: next word starts with i', words(), ['ほん', 'いし'], 'honinisi'),
  c('ambiguous: next word starts with u', words(), ['ほん', 'うし'], 'honunusi'),
  c('ambiguous: next word starts with e', words(), ['ほん', 'えき'], 'honeneki'),
  c('ambiguous: next word starts with o', words(), ['ほん', 'おか'], 'hononoka'),
  c('ambiguous: next word starts with y', words(), ['ほん', 'やま'], 'honynyama'),
  c('ambiguous: before a na-row word the second n is ん', words(), ['ほん', 'なつ'], 'honnanatu'),
  c('ambiguous: the apostrophe confirms before a vowel', words(), ['ほん', 'あめ'], 'hon\'ame'),

  c('wrong key: then the next word', words(), ['ほん', 'かわ'], 'honqkawa'),
  c('wrong key: several count one mistake', words(), ['ほん', 'かわ'], 'honqzqkawa'),
  c('wrong key: then nn', words(), ['ほん', 'かわ'], 'honqnkawa'),
  c('wrong key: before the n', words(), ['ほん', 'かわ'], 'hoqnkawa'),
  c('wrong key: space and backspace are ignored', words(), ['ほん', 'かわ'], 'hon kawa'),
  c('wrong key: katakana', words(), ['パン', 'カバ'], 'panqkaba'),

  c('final word: words', words(), ['かわ', 'ほん'], 'kawahon'),
  c('final word: imported text', text(), ['かわ', 'ほん'], 'kawahon'),
  c('final word: tatoeba lines', tatoeba('lines'), ['かわ', 'ほん'], 'kawahon'),
  c('final word: a mistake on ん is tallied', words(), ['ほん'], 'hoqn'),
  c('final word: time mode has none, the last listed word waits', time, ['かわ', 'ほん'], 'kawahonh'),

  c('final word: tatoeba time mode has none either', tatoeba('time'), ['かわ', 'ほん'], 'kawahonk'),

  c('line end with Enter: only Enter commits', text(), ['ほん', 'かわ'], 'honkkawa', { lineBreaks: [0], enterAfter: [4] }),
  c('line end with Enter: nn then Enter', text(), ['ほん', 'かわ'], 'honnkawa', { lineBreaks: [0], enterAfter: [4] }),
  c('line end with Enter: the guide keeps a single n before a vowel', text(), ['ほん', 'あめ'], 'honame', { lineBreaks: [0], enterAfter: [3] }),
  c('line end with Enter: tatoeba lines', tatoeba('lines'), ['ほん', 'かわ'], 'honkawa', { lineBreaks: [0], enterAfter: [3] }),
  c('line end with Enter: tatoeba time', tatoeba('time'), ['ほん', 'かわ'], 'honkawa', { lineBreaks: [0], enterAfter: [3] }),
  c('line end without Enter: the next line confirms', text({ lineEndEnter: false }), ['ほん', 'かわ'], 'honkawa', { lineBreaks: [0] }),
  c('line end without Enter: a vowel needs nn', text({ lineEndEnter: false }), ['ほん', 'あめ'], 'honaname', { lineBreaks: [0] }),
  c('line end without Enter: tatoeba lines', tatoeba('lines', { lineEndEnter: false }), ['ほん', 'かわ'], 'honkawa', { lineBreaks: [0] }),

  c('mistake: a wrong key while ん waits is the next word\'s', words(), ['ほん', 'かわ'], 'honjkawa'),
  c('mistake: ん and the next kana each get one', words(), ['ほん', 'かわ'], 'hoqnjkawa'),
  c('mistake: the next word keeps it when the second n follows', words(), ['ほん', 'かわ'], 'honjnkawa'),
  c('mistake: before a word that needs nn it is ん\'s', words(), ['ほん', 'あめ'], 'honjname'),
  c('mistake: a key before the n that starts the next word', words(), ['ほん', 'かわ'], 'hoknkawa'),
  c('mistake: the next word starts with a two-kana chunk', words(), ['ほん', 'きゃく'], 'honjkyaku'),
  c('mistake: a disabled family splits the next word\'s first kana', words({ disabledStyles: ['f'] }), ['ほん', 'ふぁん'], 'honjfuxann'),
  c('mistake: the next word is one keystroke', words(), ['ほん', '。'], 'honj.'),
  c('mistake: it does not carry to a later word', words(), ['ほん', 'かわ', 'いし'], 'honjkawaisi'),
  c('mistake: time mode', time, ['ほん', 'ほん'], 'honjhonjho'),
  c('mistake: at a line end without Enter', text({ lineEndEnter: false }), ['ほん', 'かわ'], 'honjkawa', { lineBreaks: [0] }),
  c('mistake: at a line end that waits for Enter it is ん\'s', text(), ['ほん', 'かわ'], 'honjnkawa', { lineBreaks: [0], enterAfter: [5] }),

  c('guide: ん after another first kana, before a vowel', words(), ['にほん', 'あめ'], 'nihonname'),
  c('guide: a later word that needs nn', words(), ['かわ', 'ほん', 'あめ'], 'kawahonname'),
  c('guide: a ん inside the word keeps a single n', words(), ['ほんほん', 'あめ'], 'honhonname'),
  c('guide: nn with Hepburn off', words({ disabledStyles: ['hepburn'] }), ['しん', 'あめ'], 'sinname'),
  c('guide style: c spells the next word', words({ guideStyles: ['c'] }), ['ほん', 'かわ'], 'honcawa'),
  c('nApos disabled: the apostrophe is a wrong key', words({ disabledStyles: ['nApos'] }), ['ほん', 'かわ'], 'hon\'kawa'),
  c('guide style: xn starts the next word with x', words({ guideStyles: ['xn'] }), ['ほん', 'んだ'], 'honxnda'),
  c('guide style: xn, typed as the guide shows it', words({ guideStyles: ['xn'] }), ['ほん', 'んだ'], 'hoxnxnda'),
  c('time mode: a single word has no next word to show', time, ['ほん'], 'honk'),

  c('inside a word ん is judged as before', words(), ['かんい', 'ほんだ'], 'kannihonda'),
  c('guide style: the apostrophe spelling stays in the guide', words({ guideStyles: ['nApos'] }), ['ほん', 'かわ'], 'honkawa'),
]

function snapshot(state: TypingTestState, config: TypingTestConfig) {
  const guide = buildRomajiGuideProgress(config, LANGUAGE, state)
  return {
    wordIndex: state.currentWordIndex,
    input: state.romajiKeystrokes,
    correct: state.correctChars,
    incorrect: state.incorrectChars,
    mistakes: state.mistakes,
    guide: guide ? { typed: guide.typed, remaining: guide.remaining, nextWordDue: guide.nextWordDue } : null,
    expected: state.status === 'finished' ? undefined : deriveExpectedChar(state, config, LANGUAGE),
    finished: state.status === 'finished',
  }
}

function run({ name, config, words: wordList, lineBreaks = [], keys }: CaseInput) {
  let state = freshState({ words: wordList, quote: null, lineBreaks, lineIndents: [], romajiCapable: true })
  const start = snapshot(state, config)
  const guideWords = buildRomajiWordsTable(config, LANGUAGE, state)
  const steps = keys.map((key) => {
    const target = stateForKeystroke(state, config, LANGUAGE, key)
    const keystroke = key === 'Enter' || state.status === 'finished' ? undefined : {
      wordIndex: target.currentWordIndex,
      expected: deriveExpectedChar(target, config, LANGUAGE, key),
      mistakeKey: deriveMistakeKey(target, config, LANGUAGE),
    }
    // useTypingTest stops feeding the reducer once the run has finished.
    const wordCount = state.words.length
    if (state.status !== 'finished') state = processRomajiKeyEvent(state, key, config, LANGUAGE)
    // The whole run's guide changes only when a refill lengthens the run.
    const refilled = state.words.length !== wordCount ? buildRomajiWordsTable(config, LANGUAGE, state) : undefined
    return { key, ...snapshot(state, config), keystroke, guideWords: refilled ?? undefined }
  })
  return { name, config, words: wordList, lineBreaks, refillWord: REFILL_WORD, guideWords, keys, start, steps }
}

/** One line per step, so a change to one keystroke is a one-line diff. */
function serialize(cases: ReturnType<typeof run>[]): string {
  const blocks = cases.map(({ steps, ...head }) => {
    const fields = Object.entries(head).map(([k, v]) => `      ${JSON.stringify(k)}: ${JSON.stringify(v)}`)
    const rows = steps.map((s) => `        ${JSON.stringify(s)}`)
    return `    {\n${fields.join(',\n')},\n      "steps": [\n${rows.join(',\n')}\n      ]\n    }`
  })
  return `{\n  "cases": [\n${blocks.join(',\n')}\n  ]\n}\n`
}

const originalVialAPI = window.vialAPI

beforeAll(async () => {
  clearLanguageCache(LANGUAGE)
  window.vialAPI = {
    ...(window.vialAPI ?? {}),
    langGet: vi.fn().mockResolvedValue({
      name: LANGUAGE, rightToLeft: false, orderedByFrequency: false, bcp47: 'ja', words: [REFILL_WORD],
    }),
  } as unknown as typeof window.vialAPI
  await getLanguageData(LANGUAGE)
})

afterAll(() => {
  clearLanguageCache(LANGUAGE)
  window.vialAPI = originalVialAPI
})

describe('fixtures/romaji-single-n.json', () => {
  it('has at least 40 cases with distinct names', () => {
    expect(CASES.length).toBeGreaterThanOrEqual(40)
    expect(new Set(CASES.map((x) => x.name)).size).toBe(CASES.length)
  })

  it('matches what the engine does', () => {
    const generated = serialize(CASES.map(run))
    if (process.env.UPDATE_FIXTURES) writeFileSync(FIXTURE, generated)
    expect(JSON.parse(generated)).toEqual(JSON.parse(readFileSync(FIXTURE, 'utf8')))
  })
})
