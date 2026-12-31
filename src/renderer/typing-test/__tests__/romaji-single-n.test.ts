// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom
//
// A word-final ん completes on a single "n". While that "n" is waiting, the
// next word's first keystroke confirms it, unless it is a vowel, "n" or "y".

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { renderHook, act } from '@testing-library/react'
import { useTypingTest, type UseTypingTestOptions } from '../useTypingTest'
import { freshState, type TypingTestState } from '../run-state'
import { processRomajiKeyEvent, buildRomajiGuideProgress, buildRomajiWordsTable } from '../romaji-input'
import { deriveExpectedChar, deriveMistakeKey, stateForKeystroke } from '../expected-char'
import { RunLogRecorder, type RunLogRecordContext } from '../run-log-recorder'
import { clearLanguageCache, getLanguageData, clearFileImportTextCache } from '../word-generator'
import type { TypingTestConfig, RomajiDetailSettings } from '../types'

const KANA = 'japanese_hiragana'

const mockLangGet = vi.fn()
const mockTextGet = vi.fn()
const originalVialAPI = window.vialAPI

beforeEach(() => {
  vi.clearAllMocks()
  clearFileImportTextCache()
  clearLanguageCache(KANA)
  window.vialAPI = {
    ...(window.vialAPI ?? {}),
    langGet: mockLangGet,
    typingTestTextStoreGet: mockTextGet,
  } as unknown as typeof window.vialAPI
})

afterEach(() => {
  clearFileImportTextCache()
  clearLanguageCache(KANA)
  window.vialAPI = originalVialAPI
})

async function seedLanguage(words: string[]): Promise<void> {
  mockLangGet.mockResolvedValueOnce({ name: KANA, rightToLeft: false, orderedByFrequency: false, bcp47: 'ja', words })
  await getLanguageData(KANA)
}

type Romaji = RomajiDetailSettings

const wordsConfig = (romaji?: Romaji): TypingTestConfig =>
  ({ mode: 'words', wordCount: 10, punctuation: false, numbers: false, romaji })
const timeConfig = (romaji?: Romaji): TypingTestConfig =>
  ({ mode: 'time', duration: 60, punctuation: false, numbers: false, romaji })
const textConfig = (romaji?: Romaji): TypingTestConfig => ({ mode: 'fileImport', textId: 't', romaji })
const tatoebaConfig = (pattern: 'lines' | 'time', romaji?: Romaji): TypingTestConfig =>
  ({ mode: 'tatoeba', language: KANA, pattern, lineCount: 5, duration: 60, romaji })

function makeState(words: string[], lineBreaks: number[] = []): TypingTestState {
  return freshState({ words, quote: null, lineBreaks, lineIndents: [], romajiCapable: true })
}

/** "Enter" is the only multi-character key these tests type. */
function typeKeys(state: TypingTestState, keys: string, config: TypingTestConfig = wordsConfig()): TypingTestState {
  const list = keys === 'Enter' ? [keys] : [...keys]
  return list.reduce((s, key) => processRomajiKeyEvent(s, key, config, KANA), state)
}

const guideOf = (state: TypingTestState, config: TypingTestConfig = wordsConfig()) =>
  buildRomajiGuideProgress(config, KANA, state)

const EVERY_MODE: [string, TypingTestConfig][] = [
  ['words', wordsConfig()],
  ['time', timeConfig()],
  ['imported text', textConfig()],
  ['tatoeba lines', tatoebaConfig('lines')],
  ['weak spot training', { ...wordsConfig(), weakSpotTrainingMode: true } as TypingTestConfig],
]

describe('1. the next word\'s first keystroke confirms a waiting ん', () => {
  it.each(EVERY_MODE)('%s: advances and counts the keystroke on the next word', async (_name, config) => {
    await seedLanguage(['ほん'])
    const waiting = typeKeys(makeState(['ほん', 'かわ', 'いし']), 'hon', config)
    expect(waiting.currentWordIndex).toBe(0)
    expect(waiting.romajiKeystrokes).toBe('hon')

    const next = typeKeys(waiting, 'k', config)
    expect(next.currentWordIndex).toBe(1)
    expect(next.romajiKeystrokes).toBe('k')
    expect(next.correctChars).toBe(4)
    expect(next.confirmedChars).toBe(4)
    expect(next.incorrectChars).toBe(0)
    expect(next.wordResults).toEqual([{ word: 'ほん', typed: 'hon', correct: true }])
  })

  it('time mode: the confirming keystroke refills the word supply', async () => {
    await seedLanguage(['ほん'])
    const state = typeKeys(makeState(['ほん', 'ほん']), 'honh', timeConfig())
    expect(state.currentWordIndex).toBe(1)
    expect(state.words).toHaveLength(62)
    // The refilled word confirms the next waiting ん like any other.
    const after = typeKeys(state, 'onh', timeConfig())
    expect(after.currentWordIndex).toBe(2)
    expect(after.status).toBe('running')
  })

  it('a next word completed by that one keystroke completes too', () => {
    const state = typeKeys(makeState(['ほん', '。']), 'hon.')
    expect(state.status).toBe('finished')
    expect(state.wordResults.map((w) => w.typed)).toEqual(['hon', '.'])
    expect(state.correctChars).toBe(4)
  })

  it('a katakana word waits the same way', () => {
    const state = typeKeys(makeState(['パン', 'カバ']), 'pank')
    expect(state.currentWordIndex).toBe(1)
  })

  it('a consonant spelling of a vowel kana confirms too', () => {
    const state = typeKeys(makeState(['ほん', 'うし']), 'honw')
    expect(state.currentWordIndex).toBe(1)
    expect(state.romajiKeystrokes).toBe('w')
  })

  it('honours disabled styles when judging the next word', () => {
    const config = wordsConfig({ disabledStyles: ['c'] })
    const waiting = typeKeys(makeState(['ほん', 'かわ']), 'hon', config)
    const rejected = typeKeys(waiting, 'c', config)
    expect(rejected.currentWordIndex).toBe(0)
    expect(rejected.incorrectChars).toBe(1)
    expect(typeKeys(makeState(['ほん', 'かわ']), 'honc').currentWordIndex).toBe(1)
  })
})

describe('2. typing "nn"', () => {
  it('takes the second "n" as ん\'s own, not the next word\'s', () => {
    const state = typeKeys(makeState(['ほん', 'かわ']), 'honn')
    expect(state.currentWordIndex).toBe(1)
    expect(state.romajiKeystrokes).toBe('')
    expect(state.correctChars).toBe(4)
  })

  it('keeps the second "n" even before a な-row word', () => {
    const state = typeKeys(makeState(['ほん', 'なつ']), 'honn')
    expect(state.currentWordIndex).toBe(1)
    expect(state.romajiKeystrokes).toBe('')
  })

  it('still accepts "n\'" and "xn"', () => {
    expect(typeKeys(makeState(['ほん', 'かわ']), 'hon\'').currentWordIndex).toBe(1)
    expect(typeKeys(makeState(['ほん', 'かわ']), 'hoxn').currentWordIndex).toBe(1)
  })

  it('on the run\'s final word the first "n" finishes and the second is not counted', () => {
    const state = typeKeys(makeState(['ほん']), 'honn')
    expect(state.status).toBe('finished')
    expect(state.correctChars).toBe(3)
    expect(state.incorrectChars).toBe(0)
  })
})

describe('3. a next word starting with a vowel, n or y needs "nn"', () => {
  it.each([['あめ', 'a'], ['いし', 'i'], ['うし', 'u'], ['えき', 'e'], ['おか', 'o'], ['やま', 'y']])(
    'rejects the first keystroke of %s while waiting',
    (next, key) => {
      const state = typeKeys(makeState(['ほん', next]), `hon${key}`)
      expect(state.currentWordIndex).toBe(0)
      expect(state.romajiKeystrokes).toBe('hon')
      expect(state.incorrectChars).toBe(1)
      expect(typeKeys(state, `n${key}`).currentWordIndex).toBe(1)
    },
  )

  it('before a な-row word the second "n" belongs to ん', () => {
    const state = typeKeys(makeState(['ほん', 'なつ']), 'honna')
    expect(state.currentWordIndex).toBe(1)
    expect(state.romajiKeystrokes).toBe('')
    expect(state.incorrectChars).toBe(1)
  })
})

describe('4. a wrong keystroke while waiting', () => {
  it.each(EVERY_MODE)('%s: counts as incorrect and keeps waiting', async (_name, config) => {
    await seedLanguage(['ほん'])
    const state = typeKeys(makeState(['ほん', 'かわ']), 'honq', config)
    expect(state.currentWordIndex).toBe(0)
    expect(state.romajiKeystrokes).toBe('hon')
    expect(state.incorrectChars).toBe(1)
    expect(state.mistakes).toEqual({})

    const next = typeKeys(state, 'k', config)
    expect(next.currentWordIndex).toBe(1)
    expect(next.mistakes).toEqual({})
    expect(typeKeys(next, 'a', config).mistakes).toEqual({ ka: 1 })
  })
})

describe('4. whom a mistake is counted for', () => {
  const mistakesAfter = (words: string[], keys: string, config: TypingTestConfig = wordsConfig(), lineBreaks: number[] = []) =>
    typeKeys(makeState(words, lineBreaks), keys, config).mistakes

  it('a wrong key while ん waits is the next word\'s first kana', () => {
    expect(mistakesAfter(['ほん', 'かわ'], 'honjkawa')).toEqual({ ka: 1 })
    expect(mistakesAfter(['ホン', 'カワ'], 'honjkawa')).toEqual({ ka: 1 })
    expect(mistakesAfter(['ほん', 'きゃく'], 'honjkyaku')).toEqual({ kya: 1 })
    expect(mistakesAfter(['ほん', 'った'], 'honjtta')).toEqual({ tta: 1 })
    expect(mistakesAfter(['ほん', '。'], 'honj.')).toEqual({ '.': 1 })
  })

  it('wrong keys before the "n" stay on ん', () => {
    expect(mistakesAfter(['ほん', 'かわ'], 'hoqnkawa')).toEqual({ n: 1 })
    expect(mistakesAfter(['ほん', 'かわ'], 'hoqnjkawa')).toEqual({ n: 1, ka: 1 })
  })

  it('counts one mistake however many keys were wrong', () => {
    expect(mistakesAfter(['ほん', 'かわ'], 'honjqzkjawa')).toEqual({ ka: 1 })
  })

  it('stays on the next word when the second "n" follows', () => {
    expect(mistakesAfter(['ほん', 'かわ'], 'honjn')).toEqual({})
    expect(mistakesAfter(['ほん', 'かわ'], 'honjnkawa')).toEqual({ ka: 1 })
  })

  it.each([['あめ', 'ame'], ['やま', 'yama'], ['なつ', 'natu']])('is ん\'s before %s, which needs "nn"', (next, keys) => {
    expect(mistakesAfter(['ほん', next], `honjn${keys}`)).toEqual({ n: 1 })
  })

  it('at a line end follows whether the next line can confirm', () => {
    expect(mistakesAfter(['ほん', 'かわ'], 'honjkawa', textConfig({ lineEndEnter: false }), [0])).toEqual({ ka: 1 })
    // Enter required: the key is ん's, and Enter commits without tallying it.
    const waiting = typeKeys(makeState(['ほん', 'かわ'], [0]), 'honj', textConfig())
    expect(waiting.romajiSegmentErred).toBe(true)
    expect(mistakesAfter(['ほん', 'かわ'], 'honjn', textConfig(), [0])).toEqual({ n: 1 })
  })

  it('does not carry over to a later word', () => {
    expect(mistakesAfter(['ほん', 'かわ', 'いし'], 'honjkawaisi')).toEqual({ ka: 1 })
  })

  it.each([
    ['かわ', 'ka'], ['あめ', 'n'],
  ])('names the same mistake in the run log as in the tally (%s)', (next, key) => {
    const waiting = typeKeys(makeState(['ほん', next]), 'hon')
    expect(deriveMistakeKey(waiting, wordsConfig(), KANA)).toBe(key)
  })
})

describe('5. the run\'s final word', () => {
  it.each([
    ['words', wordsConfig()],
    ['imported text', textConfig()],
    ['tatoeba lines', tatoebaConfig('lines')],
  ] as [string, TypingTestConfig][])('%s: finishes on a single "n"', (_name, config) => {
    const state = typeKeys(makeState(['かわ', 'ほん']), 'kawahon', config)
    expect(state.status).toBe('finished')
    expect(state.endTime).not.toBeNull()
    expect(state.wordResults[1]).toEqual({ word: 'ほん', typed: 'hon', correct: true })
  })

  it('tallies ん\'s mistake when the single "n" finishes the run', () => {
    const state = typeKeys(makeState(['ほん']), 'hoqn')
    expect(state.status).toBe('finished')
    expect(state.mistakes).toEqual({ n: 1 })
  })

  it.each([
    ['time', timeConfig()],
    ['tatoeba time', tatoebaConfig('time')],
  ] as [string, TypingTestConfig][])('%s: the last listed word is not final', (_name, config) => {
    const state = typeKeys(makeState(['ほん']), 'hon', config)
    expect(state.status).toBe('running')
    expect(state.currentWordIndex).toBe(0)
  })
})

describe('6. line ends', () => {
  it.each([
    ['imported text', textConfig()],
    ['tatoeba lines', tatoebaConfig('lines')],
  ] as [string, TypingTestConfig][])('%s with Enter required: only Enter commits', (_name, config) => {
    const waiting = typeKeys(makeState(['ほん', 'かわ'], [0]), 'hon', config)
    const rejected = typeKeys(waiting, 'k', config)
    expect(rejected.currentWordIndex).toBe(0)
    expect(rejected.incorrectChars).toBe(1)
    const entered = typeKeys(rejected, 'Enter', config)
    expect(entered.currentWordIndex).toBe(1)
    expect(entered.romajiKeystrokes).toBe('')
  })

  it('with Enter required, "nn" then Enter still commits', () => {
    const state = typeKeys(typeKeys(makeState(['ほん', 'かわ'], [0]), 'honn', textConfig()), 'Enter', textConfig())
    expect(state.currentWordIndex).toBe(1)
  })

  it.each([
    ['imported text', textConfig({ lineEndEnter: false })],
    ['tatoeba lines', tatoebaConfig('lines', { lineEndEnter: false })],
  ] as [string, TypingTestConfig][])('%s without Enter: the next line\'s first keystroke confirms', (_name, config) => {
    const state = typeKeys(makeState(['ほん', 'かわ'], [0]), 'honk', config)
    expect(state.currentWordIndex).toBe(1)
    expect(state.romajiKeystrokes).toBe('k')
  })
})

describe('7. counting', () => {
  it('a single "n" is one correct keystroke, "nn" two', () => {
    const single = typeKeys(makeState(['ほん', 'かわ']), 'honkawa')
    expect(single.status).toBe('finished')
    expect([single.correctChars, single.confirmedChars, single.incorrectChars]).toEqual([7, 7, 0])
    const double = typeKeys(makeState(['ほん', 'かわ']), 'honnkawa')
    expect([double.correctChars, double.confirmedChars, double.incorrectChars]).toEqual([8, 8, 0])
  })
})

describe('8. guide and expected character', () => {
  it('points at the next word\'s first character while waiting', () => {
    const start = makeState(['ほん', 'かわ'])
    expect(guideOf(start)).toMatchObject({ typed: '', remaining: 'hon' })
    const waiting = typeKeys(start, 'hon')
    expect(guideOf(waiting)).toMatchObject({ typed: 'hon', remaining: '', nextWordDue: true })
    expect(deriveExpectedChar(waiting, wordsConfig(), KANA)).toBe('k')
  })

  it('spells "nn" before a word that needs it', () => {
    const start = makeState(['ほん', 'あめ'])
    expect(guideOf(start)?.remaining).toBe('honn')
    expect(buildRomajiWordsTable(wordsConfig(), KANA, start)).toEqual(['honn', 'ame'])
    const waiting = typeKeys(start, 'hon')
    expect(guideOf(waiting)).toMatchObject({ typed: 'hon', remaining: 'n' })
    expect(guideOf(waiting)?.nextWordDue).toBeUndefined()
    expect(deriveExpectedChar(waiting, wordsConfig(), KANA)).toBe('n')
  })

  it.each([['なつ'], ['やま'], ['いし']])('spells "nn" before %s', (next) => {
    expect(guideOf(makeState(['ほん', next]))?.remaining).toBe('honn')
  })

  it('keeps a single "n" on the final word and at a line end that waits for Enter', () => {
    expect(guideOf(makeState(['ほん']))?.remaining).toBe('hon')
    const atLineEnd = makeState(['ほん', 'あめ'], [0])
    expect(guideOf(atLineEnd, textConfig())?.remaining).toBe('hon')
    const waiting = typeKeys(makeState(['ほん', 'かわ'], [0]), 'hon', textConfig())
    expect(guideOf(waiting, textConfig())?.nextWordDue).toBeUndefined()
    expect(deriveExpectedChar(waiting, textConfig(), KANA)).toBeUndefined()
  })

  it('judges the confirming keystroke as the next word\'s', () => {
    const waiting = typeKeys(makeState(['ほん', 'かわ']), 'hon')
    const target = stateForKeystroke(waiting, wordsConfig(), KANA, 'k')
    expect(target.currentWordIndex).toBe(1)
    expect(deriveExpectedChar(target, wordsConfig(), KANA, 'k')).toBe('k')
    expect(deriveMistakeKey(target, wordsConfig(), KANA)).toBe('ka')
  })

  it('judges a second "n" or an apostrophe as ん\'s own', () => {
    const waiting = typeKeys(makeState(['ほん', 'かわ']), 'hon')
    for (const key of ['n', '\'']) {
      expect(stateForKeystroke(waiting, wordsConfig(), KANA, key)).toBe(waiting)
      expect(deriveExpectedChar(waiting, wordsConfig(), KANA, key)).toBe(key)
    }
  })

  it('judges a wrong keystroke against the next word\'s first character', () => {
    const waiting = typeKeys(makeState(['ほん', 'かわ']), 'hon')
    expect(stateForKeystroke(waiting, wordsConfig(), KANA, 'q')).toBe(waiting)
    expect(deriveExpectedChar(waiting, wordsConfig(), KANA, 'q')).toBe('k')
    expect(deriveMistakeKey(waiting, wordsConfig(), KANA)).toBe('ka')
  })
})

describe('10. other input methods', () => {
  it('leaves a matcher that is not waiting alone', () => {
    const state = typeKeys(makeState(['ほ', 'かわ']), 'h')
    expect(stateForKeystroke(state, wordsConfig(), KANA, 'k')).toBe(state)
  })

  it('direct and kana configs are not moved on', () => {
    const waiting = typeKeys(makeState(['ほん', 'かわ']), 'hon')
    const direct = { ...wordsConfig(), romajiInput: false } as TypingTestConfig
    expect(stateForKeystroke(waiting, direct, KANA, 'k')).toBe(waiting)
    expect(stateForKeystroke(waiting, wordsConfig({ inputMethod: 'kana' }), KANA, 'k')).toBe(waiting)
  })
})

// ---------------------------------------------------------------------------
// Through the hook
// ---------------------------------------------------------------------------

type Hook = { current: ReturnType<typeof useTypingTest> }

function press(result: Hook, keys: string): void {
  for (const key of keys) act(() => result.current.processKeyEvent(key, false, false, false))
}

let textCounter = 0

async function renderText(text: string, romaji?: Romaji, options?: UseTypingTestOptions<unknown>): Promise<Hook> {
  const textId = `single-n-${textCounter++}`
  mockTextGet.mockResolvedValue({
    success: true,
    data: { meta: { id: textId, romajiCapable: true }, data: { name: 'T', text } },
  })
  const { result } = renderHook(() => useTypingTest(undefined, 'english', options))
  await act(async () => {
    await result.current.setConfig({ mode: 'fileImport', textId, romaji })
  })
  return result
}

describe('9. pause and resume', () => {
  it('restores a waiting "n"', async () => {
    const result = await renderText('ほん かわ')
    press(result, 'hon')
    const memory = result.current.captureMemory()
    act(() => result.current.pause())
    await act(async () => {
      await result.current.restoreState(memory!, true)
    })
    expect(result.current.state.romajiKeystrokes).toBe('hon')
    expect(result.current.state.currentWordIndex).toBe(0)
    expect(result.current.romajiGuide).toMatchObject({ typed: 'hon', remaining: '', nextWordDue: true })

    press(result, 'k')
    expect(result.current.state.currentWordIndex).toBe(1)
    expect(result.current.state.correctChars).toBe(4)
  })

  it('writes no keystroke field when nothing is half typed', async () => {
    const result = await renderText('ほん かわ')
    expect(result.current.captureMemory()).not.toHaveProperty('romajiKeystrokes')
  })

  it('resumes a memory without the field at the start of the word', async () => {
    const result = await renderText('ほん かわ')
    press(result, 'hon')
    const { romajiKeystrokes: _dropped, ...memory } = result.current.captureMemory()!
    await act(async () => {
      await result.current.restoreState(memory, true)
    })
    expect(result.current.state.romajiKeystrokes).toBe('')
  })
})

describe('weak spot training', () => {
  it('a single "n" confirms in a biased run', async () => {
    await seedLanguage(['ほん'])
    const getMistakeProfile = vi.fn().mockReturnValue({ weights: { n: 1 }, keystrokes: 100, weakTokenCount: 1, topWeakTokens: ['n'] })
    const config = { ...wordsConfig(), weakSpotTrainingMode: true } as TypingTestConfig
    const { result } = renderHook(() => useTypingTest(config, KANA, { getMistakeProfile }))
    expect(result.current.state.weakSpotProfile).toBeDefined()
    press(result, 'honh')
    expect(result.current.state.currentWordIndex).toBe(1)
    expect(result.current.state.romajiKeystrokes).toBe('h')
  })
})

describe('quote mode', () => {
  it('never judges romaji, so no guide appears', () => {
    const { result } = renderHook(() => useTypingTest({ mode: 'quote', quoteLength: 'short' }, KANA))
    expect(result.current.romajiGuide).toBeNull()
    press(result, 'n')
    expect(result.current.state.currentInput).toBe('n')
  })
})

describe('run log', () => {
  it('files the confirming keystroke under the next word, and judges "nn" as correct', async () => {
    const recorder = new RunLogRecorder()
    let context: RunLogRecordContext
    let ts = 1000
    const options: UseTypingTestOptions<unknown> = {
      onPrepareAnalyticsEvent: () => true,
      onNoteCharContext: (runId, wordIndex, getExpected, getMistake) => {
        context = { typingTestLabel: 'T', runId, consentAccepted: true, windowFocused: true }
        recorder.noteCharContext(context, wordIndex, getExpected(), getMistake())
      },
      onEmitAnalyticsEvent: (_prepared, event) => {
        ts += 10
        recorder.record(context, event)
        recorder.noteRegistration(context, 0, 0, ts, 99, () => undefined)
        recorder.record(context, {
          kind: 'matrix', row: 0, col: 0, layer: 0, keycode: 4, ts, action: 'press', overlap: false,
        } as never)
      },
    }
    const result = await renderText('ほん かん たこ', undefined, options)
    // Word 0 is confirmed by "k", word 1 by its second "n".
    press(result, 'honqkanntako')
    expect(result.current.state.status).toBe('finished')

    const log = recorder.finish(result.current.state.wordResults, {
      runId: result.current.state.runId, uid: 'u', startedAtMs: 0, durationMs: 1, mode: 'fileImport', language: 'english',
    } as never)!
    const keys = log.words.map((w) => w.keystrokes.map((k) => [k.expectedChar, k.correct, k.mistakeKey ?? null]))
    expect(keys[0]).toEqual([
      ['h', true, null], ['o', true, null], ['n', true, null], ['k', false, 'ka'],
    ])
    expect(keys[1]).toEqual([
      ['k', true, null], ['a', true, null], ['n', true, null], ['n', true, null],
    ])
    expect(keys[2].map((k) => k[1])).toEqual([true, true, true, true])
    expect(result.current.state.mistakes).toEqual({ ka: 1 })
  })

  it('names the next word\'s kana for a confirming key spelled unlike the guide', async () => {
    // The recorder reads the thunks at once, before the key changes the run.
    const noted: unknown[][] = []
    const result = await renderText('ほん うし', undefined, {
      onPrepareAnalyticsEvent: () => true,
      onNoteCharContext: (_runId, wordIndex, getExpected, getMistake) => {
        noted.push([wordIndex, getExpected(), getMistake()])
      },
    })
    press(result, 'honw')
    expect(noted[3]).toEqual([1, 'u', 'u'])
  })
})

describe('a miss on a final ん that Enter commits', () => {
  it('is counted', () => {
    const config = textConfig()
    const rejected = typeKeys(makeState(['ほん', 'かわ'], [0]), 'honj', config)
    const entered = typeKeys(rejected, 'Enter', config)
    expect(entered.currentWordIndex).toBe(1)
    expect(entered.mistakes).toEqual({ n: 1 })
  })

  it('is not made of a key rejected after a word that was complete', () => {
    const config = textConfig()
    const rejected = typeKeys(makeState(['かわ', 'ほん'], [0]), 'kawaj', config)
    expect(typeKeys(rejected, 'Enter', config).mistakes).toEqual({})
  })
})

describe('the guide of んん', () => {
  it('spells the first ん with two keys, which is what completes the word', () => {
    const state = makeState(['あんんか'])
    expect(guideOf(state)?.remaining).toBe('annnka')
    const done = typeKeys(state, 'annnka')
    expect(done.wordResults).toHaveLength(1)
    expect(done.incorrectChars).toBe(0)
  })

  it('expects the second n of the first ん', () => {
    const state = typeKeys(makeState(['あんんか']), 'an')
    expect(deriveExpectedChar(state, wordsConfig(), KANA)).toBe('n')
    expect(guideOf(state)?.remaining).toBe('nnka')
  })

  it('counts a mistake on the first ん under n', () => {
    const done = typeKeys(makeState(['あんんか']), 'ajnnnka')
    expect(done.mistakes).toEqual({ n: 1 })
  })
})

describe('a single n before another ん, with xn shown', () => {
  const config = wordsConfig({ guideStyles: ['xn'] })

  // The guide asks for the second n of the first ん then, and the next ん's
  // x is taken just as well.
  it('expects the x that starts the next ん', () => {
    const state = typeKeys(makeState(['んんか']), 'n', config)
    expect(deriveExpectedChar(state, config, KANA, 'x')).toBe('x')
    const done = typeKeys(state, 'xnka', config)
    expect(done.wordResults).toHaveLength(1)
    expect(done.incorrectChars).toBe(0)
  })

  it('still expects the second n of a key that is not taken', () => {
    const state = typeKeys(makeState(['んんか']), 'n', config)
    expect(deriveExpectedChar(state, config, KANA, 'q')).toBe('n')
  })
})
