// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom
// Drives the real Typing Test hooks, wired as useInputModes wires them,
// through the runs of pipette-typing-test-scenarios.ts and records after
// every event what the hooks show and send. Run by pipette-typing-test.ts.

import { writeFileSync } from 'node:fs'
import { gzipSync } from 'node:zlib'
import { it, vi } from 'vitest'
import { act, cleanup, renderHook } from '@testing-library/react'
import { useLayoutEffect, useRef } from 'react'
import { useTypingTest } from '../../src/renderer/typing-test/useTypingTest'
import { createMistakeProfileCache } from '../../src/renderer/typing-test/weak-spot-profile'
import { clearLanguageCache } from '../../src/renderer/typing-test/word-generator/word-generator'
import { clearTatoebaPackCache } from '../../src/renderer/typing-test/word-generator/tatoeba-pack'
import { clearFileImportTextCache } from '../../src/renderer/typing-test/word-generator/file-import-text'
import { isRomajiInputActive } from '../../src/renderer/typing-test/romaji-input'
import { isKanaInputActive } from '../../src/renderer/typing-test/kana-input'
import { extractTokenIntervals } from '../../src/renderer/typing-test/weak-spot-timing'
import { useTypingAnalyticsSink } from '../../src/renderer/components/editors/use-typing-analytics-sink'
import { computeRecordingTags } from '../../src/renderer/components/editors/compute-recording-tags'
import { useTypingTestResultSave } from '../../src/renderer/components/editors/use-typing-test-result-save'
import { setProtocol } from '../../src/shared/keycodes/keycodes'
import type { TypingTestConfig } from '../../src/renderer/typing-test/types'
import type { TypingTestMemory, TypingTestResult } from '../../src/shared/types/pipette-settings'
import { encode } from './pipette-typing-test-record'
import { recordHeatmap } from './pipette-typing-test-heatmap'
import { recordHistory } from './pipette-typing-test-history'
import {
  CODE_POSITIONS, FILE_IMPORTS, keymapEntries, LANGUAGES, positionFor, randomScenarios, SCRIPTED, TATOEBA,
  type Scenario,
} from './pipette-typing-test-scenarios'

const START = Date.UTC(2025, 5, 15, 3, 30, 0)
const KEYBOARD = { uid: 'kb-uid', vendorId: 0xfeed, productId: 1, productName: 'Board' }

function mulberry32(seed: number): () => number {
  let a = seed >>> 0
  return () => {
    a = (a + 0x6d2b79f5) >>> 0
    let t = a
    t = Math.imul(t ^ (t >>> 15), t | 1)
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61)
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}

interface Outputs {
  events: string[]
  results: string[]
  renames: [string, string][]
  logs: [string, string][]
  flushes: string[]
  recKeystrokes: number
  memoryCleared: number
}

const emptyOutputs = (): Outputs => ({ events: [], results: [], renames: [], logs: [], flushes: [], recKeystrokes: 0, memoryCleared: 0 })

let outputs = emptyOutputs()
let draws: number[] = []
let ids: string[] = []
let ticks: number[] = []
let idCounter = 0

function useHarness(s: Scenario, fixed: Fixed) {
  const sink = useTypingAnalyticsSink({
    typingRecordKeyboard: s.keyboard ? KEYBOARD : undefined,
    onRecKeystroke: () => { outputs.recKeystrokes++ },
    recordingConsentAccepted: s.consent ?? false,
  })
  const typingTest = useTypingTest(s.config, s.language, {
    onPrepareAnalyticsEvent: sink.prepareAnalyticsEvent,
    onEmitAnalyticsEvent: sink.emitAnalyticsEvent,
    onNoteKeystrokeRegistration: sink.runLog.noteRegistration,
    onNoteCharContext: sink.runLog.noteCharContext,
    tappingTermMs: s.tappingTerm,
    getMistakeProfile: fixed.getMistakeProfile,
  })
  const pristine = useRef(typingTest.state.runId)
  computeRecordingTags({
    typingTest, typingTestMode: true, typingTestViewOnly: false, recordingActive: s.recording ?? false,
    pristineRunId: pristine.current, refs: sink,
  })
  const lineSnapshotRef = useRef<{ runId: string; wordCount: number; lines: number[][] | null } | null>(null)
  useLayoutEffect(() => {
    const width = s.lineWidth
    const { runId, words } = typingTest.state
    const lines = width
      ? Array.from({ length: Math.ceil(words.length / width) }, (_, i) =>
          words.slice(i * width, (i + 1) * width).map((_w, j) => i * width + j))
      : null
    lineSnapshotRef.current = { runId, wordCount: words.length, lines }
  })
  const save = useTypingTestResultSave({
    typingTest,
    typingTestViewOnly: false,
    onSaveTypingTestResult: fixed.onSave,
    saveUnnamed: s.saveUnnamed ?? true,
    typingTestHistory: s.history ?? fixed.history,
    onRenameTypingTestResult: fixed.onRename,
    savedMemoryRef: fixed.savedMemoryRef,
    onMemoryChangeRef: fixed.onMemoryChangeRef,
    keyboardRef: sink.keyboardRef,
    flushAfterPendingEmits: sink.flushAfterPendingEmits,
    runLog: sink.runLog,
    lineSnapshotRef,
  })
  return { sink, typingTest, save }
}

interface Fixed {
  history: TypingTestResult[]
  getMistakeProfile: NonNullable<NonNullable<Parameters<typeof useTypingTest>[2]>['getMistakeProfile']>
  onSave: (r: TypingTestResult) => void
  onRename: (date: string, name: string) => void
  savedMemoryRef: { current: TypingTestMemory | undefined }
  onMemoryChangeRef: { current: ((m: TypingTestMemory | undefined) => void) | undefined }
}

type Harness = { current: ReturnType<typeof useHarness> }

interface TypeOptions {
  matrix?: boolean
  rollover?: boolean
  noise?: number
  pace?: number
  limit?: number
  shiftStuck?: boolean
}

interface KeyOptions {
  code?: string
  shift?: boolean
  ctrl?: boolean
  alt?: boolean
  meta?: boolean
  advance?: number
}

const ASCII_CODES: Record<string, string> = {
  ' ': 'Space', '.': 'Period', ',': 'Comma', '/': 'Slash', ';': 'Semicolon', "'": 'Quote', '-': 'Minus', '=': 'Equal',
  '[': 'BracketLeft', ']': 'BracketRight', '\\': 'Backslash', '`': 'Backquote', Enter: 'Enter', Backspace: 'Backspace',
}

function codeFor(key: string): string {
  if (/^[a-zA-Z]$/.test(key)) return `Key${key.toUpperCase()}`
  if (/^[0-9]$/.test(key)) return `Digit${key}`
  return ASCII_CODES[key] ?? ''
}

export class Driver {
  steps: Record<string, unknown>[] = []
  private previous = new Map<string, string>()
  private readonly rng: () => number
  private readonly keymap = new Map<string, number>(keymapEntries().map(([l, r, c, code]) => [`${l},${r},${c}`, code]))
  private held: [number, number][] = []

  constructor(private readonly s: Scenario, private readonly h: Harness, private readonly fixed: Fixed) {
    this.rng = mulberry32(s.seed ^ 0x5eed)
  }

  observe(): Record<string, unknown> {
    const { typingTest: t, save } = this.h.current
    const flat: Record<string, unknown> = {}
    const put = (prefix: string, value: object | null): void => {
      flat[prefix] = value === null ? null : true
      for (const [k, v] of Object.entries(value ?? {})) flat[`${prefix}.${k}`] = encode(v) ?? null
    }
    put('state', t.state)
    put('romaji', t.romajiGuide)
    put('kana', t.kanaGuide)
    put('gate', t.weakSpotGate)
    put('metrics', {
      wpm: t.wpm, kpm: t.kpm, accuracy: t.accuracy, kspc: t.kspc,
      elapsedSeconds: t.elapsedSeconds, remainingSeconds: t.remainingSeconds,
    })
    flat.config = encode(t.config)
    flat.language = t.language
    flat.languageLoading = t.isLanguageLoading
    flat.effectiveLayer = t.effectiveLayer
    flat.finishedResult = save.finishedResult ? JSON.stringify(save.finishedResult) : null
    flat.lastLog = save.lastFinishedLog ? save.lastFinishedLog.runId : null
    return flat
  }

  private diff(): Record<string, unknown> {
    const next = this.observe()
    const changed: Record<string, unknown> = {}
    const seen = new Map<string, string>()
    for (const [k, v] of Object.entries(next)) {
      const text = JSON.stringify(v ?? null)
      seen.set(k, text)
      if (this.previous.get(k) !== text) changed[k] = v ?? null
    }
    // A property that went away is an undefined one.
    for (const k of this.previous.keys()) if (!seen.has(k)) changed[k] = null
    this.previous = seen
    return changed
  }

  private async settle(): Promise<void> {
    for (let i = 0; i < 40; i++) await Promise.resolve()
  }

  async record(event: Record<string, unknown>, run: () => unknown, advance = 0): Promise<void> {
    draws = []
    ids = []
    ticks = []
    outputs = emptyOutputs()
    let countdown = false
    let left = advance
    while (left > 0) {
      const chunk = vi.getTimerCount() === 0 ? left : Math.min(10, left)
      const before = this.h.current.typingTest.state.status
      await act(async () => { await vi.advanceTimersByTimeAsync(chunk) })
      if (before === 'countdown' && this.h.current.typingTest.state.status === 'waiting') countdown = true
      left -= chunk
    }
    const now = Date.now()
    await act(async () => {
      await run()
      await this.settle()
    })
    await act(async () => { await this.settle() })
    this.steps.push({ ...event, now, random: draws, ids, ticks, countdown, expect: this.diff(), out: outputs })
  }

  init(): void {
    this.steps.push({ op: 'init', now: Date.now(), random: draws, ids, ticks: [], countdown: false, expect: this.diff(), out: outputs })
  }

  private get t() {
    return this.h.current.typingTest
  }

  async advance(ms: number): Promise<void> {
    await this.record({ op: 'none' }, () => {}, ms)
  }

  async key(key: string, o: KeyOptions = {}): Promise<void> {
    const code = o.code ?? (codeFor(key) || undefined)
    const event = { op: 'key', key, code: code ?? null, shift: o.shift ?? false, ctrl: o.ctrl ?? false, alt: o.alt ?? false, meta: o.meta ?? false }
    await this.record(event, () => this.t.processKeyEvent(key, event.ctrl, event.alt, event.meta, code, event.shift), o.advance ?? 30)
  }

  async compositionStart(): Promise<void> {
    await this.record({ op: 'compositionStart' }, () => this.t.processCompositionStart(), 30)
  }

  async compositionUpdate(data: string): Promise<void> {
    await this.record({ op: 'compositionUpdate', data }, () => this.t.processCompositionUpdate(data), 30)
  }

  async compositionEnd(data: string): Promise<void> {
    await this.record({ op: 'compositionEnd', data }, () => this.t.processCompositionEnd(data), 30)
  }

  async insert(text: string): Promise<void> {
    await this.record({ op: 'insert', text }, () => this.t.processInsertedText(text), 30)
  }

  async restart(): Promise<void> {
    await this.record({ op: 'restart' }, () => this.t.restart(), 30)
  }

  async restartWithCountdown(): Promise<void> {
    await this.record({ op: 'restartWithCountdown' }, () => this.t.restartWithCountdown(), 30)
  }

  async setConfig(config: TypingTestConfig): Promise<void> {
    await this.record({ op: 'setConfig', config }, () => this.t.setConfig(config), 30)
  }

  async setLanguage(language: string): Promise<void> {
    await this.record({ op: 'setLanguage', language }, () => this.t.setLanguage(language), 30)
  }

  async setBaseLayer(layer: number): Promise<void> {
    await this.record({ op: 'setBaseLayer', layer }, () => this.t.setBaseLayer(layer), 30)
  }

  async setFocus(focused: boolean): Promise<void> {
    await this.record({ op: 'setFocus', focused }, () => this.t.setWindowFocused(focused), 30)
  }

  /** As useInputModes pauses a run. */
  async pause(): Promise<void> {
    const event: Record<string, unknown> = { op: 'pause' }
    await this.record(event, () => {
      const memory = this.t.captureMemory()
      event.memory = memory ? JSON.stringify(memory) : null
      if (!memory) return
      this.fixed.savedMemoryRef.current = memory
      this.t.pause()
      this.h.current.sink.runLog.discardRun(memory.runId!)
    }, 30)
    this.steps[this.steps.length - 1].memory = event.memory
  }

  async resume(resume: boolean): Promise<void> {
    const memory = this.fixed.savedMemoryRef.current
    if (!memory) return
    await this.record({ op: 'restore', memory: JSON.stringify(memory), resume }, async () => {
      await this.t.restoreState(memory, resume)
    }, 30)
  }

  async restoreMissing(textId: string): Promise<void> {
    const memory: TypingTestMemory = {
      textId, currentWordIndex: 1, currentInput: 'a', wordResults: [], correctChars: 1, incorrectChars: 0,
      elapsedMs: 10, wpmHistory: [], savedAt: '2026-01-01T00:00:00.000Z',
    }
    await this.record({ op: 'restore', memory: JSON.stringify(memory), resume: true }, async () => {
      await this.t.restoreState(memory, true)
    }, 30)
    // A snapshot of an older version: no run id and no key counts.
    const old = { ...memory, textId: 'code', currentWordIndex: 99 }
    await this.record({ op: 'restore', memory: JSON.stringify(old), resume: false }, async () => {
      await this.t.restoreState(old, false)
    }, 30)
    await this.pause()
    await this.resume(true)
  }

  async name(name: string): Promise<void> {
    await this.record({ op: 'name', name }, () => this.h.current.save.nameFinishedResult(name), 30)
  }

  async reset(): Promise<void> {
    await this.record({ op: 'reset' }, () => this.t.resetMatrixPressTracking(), 30)
  }

  async frame(pressed: [number, number][], o: { advance?: number; ambient?: boolean }): Promise<void> {
    this.held = pressed
    const set = new Set(pressed.map(([r, c]) => `${r},${c}`))
    await this.record({ op: 'frame', pressed, ambient: o.ambient ?? false }, () => {
      this.t.processMatrixFrame(set, this.keymap, o.ambient ? { ambient: true } : undefined)
    }, o.advance ?? 20)
  }

  /** The key that goes on with the current word. */
  private nextKey(shiftStuck: boolean): { key: string; code?: string; shift?: boolean } | null {
    const t = this.t
    const s = t.state
    const word = s.words[s.currentWordIndex]
    if (word === undefined) return null
    if (isRomajiInputActive(t.config, t.language, s.romajiCapable)) {
      const remaining = t.romajiGuide?.remaining ?? ''
      if (remaining !== '') return { key: remaining[0].toLowerCase() }
      // A word-final ん typed with one "n" is finished here by Enter at a
      // line end, and by a second "n" elsewhere.
      return { key: s.lineBreaks.has(s.currentWordIndex) ? 'Enter' : 'n' }
    }
    if (isKanaInputActive(t.config, t.language, s.romajiCapable)) {
      const unit = t.kanaGuide?.remaining[0]
      if (!unit) return { key: 'Enter' }
      if (!unit.strokes) return { key: unit.char, code: 'KeyZ' }
      const stroke = unit.strokes[s.kanaAwaitingMark ? 1 : 0]
      const letter = /^Key(.)$/.exec(stroke.code)?.[1].toLowerCase()
      const shift = stroke.shift || (shiftStuck && this.rng() < 0.5)
      return { key: letter ?? ']', code: stroke.code, shift }
    }
    const at = s.currentInput.length
    if (at < word.length) {
      // A surrogate pair comes in one piece, as a key does; a Backspace can
      // have left half of one, which only another Backspace removes.
      const point = word.codePointAt(at)!
      return { key: point >= 0xdc00 && point <= 0xdfff ? 'Backspace' : String.fromCodePoint(point) }
    }
    return { key: s.lineBreaks.has(s.currentWordIndex) ? 'Enter' : ' ' }
  }

  private async typeOne(next: { key: string; code?: string; shift?: boolean }, o: TypeOptions): Promise<void> {
    const position = o.matrix
      ? (next.code && CODE_POSITIONS[next.code]) || positionFor(next.code?.startsWith('Key') ? next.code.slice(3) : next.key)
      : undefined
    const advance = o.pace ?? 40 + Math.floor(this.rng() * 12) * 10
    if (position) {
      const carried = o.rollover && this.rng() < 0.4 ? this.held : []
      const pressed: [number, number][] = [...carried.filter(([r, c]) => r !== position[0] || c !== position[1]), position]
      // The matrix usually sees a press after its char, sometimes before.
      const early = this.rng() < 0.3
      if (early) await this.frame(pressed, { advance: 10 })
      await this.key(next.key, { code: next.code, shift: next.shift, advance })
      if (!early) await this.frame(pressed, { advance: 10 })
      if (!o.rollover || this.rng() < 0.6) await this.frame([], { advance: 10 + Math.floor(this.rng() * 8) * 10 })
    } else {
      await this.key(next.key, { code: next.code, shift: next.shift, advance })
    }
  }

  /** `count` correct keys. */
  async correct(count: number, o: TypeOptions): Promise<void> {
    for (let i = 0; i < count; i++) {
      const next = this.nextKey(o.shiftStuck ?? false)
      if (!next) return
      await this.typeOne(next, o)
    }
  }

  /** Keys until the run finishes, with mistakes and corrections. */
  async typeAll(o: TypeOptions): Promise<void> {
    const limit = o.limit ?? 600
    for (let i = 0; i < limit; i++) {
      const next = this.nextKey(o.shiftStuck ?? false)
      const status = this.t.state.status
      if (!next || status === 'finished' || status === 'paused') return
      const r = this.rng()
      const noise = o.noise ?? 0
      if (r < noise * 0.5) await this.typeOne({ key: 'abkns'[Math.floor(this.rng() * 5)] }, o)
      else if (r < noise * 0.75) await this.typeOne({ key: 'Backspace' }, o)
      else if (r < noise * 0.85) await this.typeOne({ key: ' ' }, o)
      else if (r < noise) await this.typeOne({ key: 'Enter' }, o)
      else await this.typeOne(next, o)
    }
  }

  async random(count: number): Promise<void> {
    for (let i = 0; i < count; i++) {
      const r = this.rng()
      const next = this.nextKey(false)
      if (r < 0.5 && next) await this.typeOne(next, { matrix: this.rng() < 0.7, rollover: true })
      else if (r < 0.58) await this.typeOne({ key: 'aeiknstuy'[Math.floor(this.rng() * 9)] }, { matrix: true })
      else if (r < 0.64) await this.typeOne({ key: 'Backspace' }, { matrix: this.rng() < 0.5 })
      else if (r < 0.67) await this.key(' ')
      else if (r < 0.7) await this.key('Enter')
      else if (r < 0.71) await this.key('Shift')
      else if (r < 0.74) await this.advance(10 * Math.floor(this.rng() * 250))
      else if (r < 0.76) { await this.compositionStart(); await this.compositionUpdate('あ'); await this.compositionEnd(this.rng() < 0.5 ? '' : 'あい') }
      else if (r < 0.77) await this.insert(this.rng() < 0.5 ? 'a' : 'ab')
      else if (r < 0.78) await this.pause()
      else if (r < 0.80) await this.resume(this.rng() < 0.7)
      else if (r < 0.807) await this.restart()
      else if (r < 0.812) await this.restartWithCountdown()
      else if (r < 0.82) await this.setFocus(this.rng() < 0.3 ? false : true)
      else if (r < 0.83) await this.reset()
      else if (r < 0.86) {
        const keys: [number, number][] = []
        for (let k = 0; k < 3; k++) if (this.rng() < 0.5) keys.push([Math.floor(this.rng() * 6), Math.floor(this.rng() * 10)])
        const unique = [...new Map(keys.map((k) => [k.join(), k])).values()]
        await this.frame(unique, { advance: this.rng() < 0.05 ? 300 : 20, ambient: this.rng() < 0.2 })
      } else if (next) await this.typeOne(next, {})
      if (this.t.state.status === 'finished' && this.rng() < 0.4) await this.restart()
      if (this.t.state.status === 'paused' && this.rng() < 0.6) await this.resume(true)
    }
  }
}

async function runScenario(s: Scenario): Promise<unknown> {
  vi.useFakeTimers()
  vi.setSystemTime(START)
  // Runs are timed on this clock; the replay reads both from one.
  vi.spyOn(performance, 'now').mockImplementation(() => Date.now())
  const setIntervalFake = globalThis.setInterval
  globalThis.setInterval = ((fn: () => void, ms?: number) =>
    setIntervalFake(() => { ticks.push(Date.now()); fn() }, ms)) as typeof setInterval
  const rng = mulberry32(s.seed)
  // React's act() draws numbers of its own; only the app's draws are the
  // run's.
  const original = Math.random
  Math.random = () => {
    if (!new Error().stack!.split('\n')[2].includes('/src/')) return original()
    const v = rng()
    draws.push(v)
    return v
  }
  idCounter = 0
  vi.spyOn(globalThis.crypto, 'randomUUID').mockImplementation(() => {
    const id = `00000000-0000-4000-8000-${String(++idCounter).padStart(12, '0')}` as const
    ids.push(id)
    return id
  })
  setProtocol(6)
  for (const name of Object.keys(LANGUAGES)) clearLanguageCache(name)
  clearTatoebaPackCache()
  clearFileImportTextCache()
  window.vialAPI = {
    langGet: vi.fn(async (name: string, provider?: string) => {
      if (name === 'broken') throw new Error('broken')
      return provider === 'tatoeba' ? TATOEBA[name] : LANGUAGES[name]
    }),
    typingTestTextStoreGet: vi.fn(async (id: string) => (
      FILE_IMPORTS[id] ? { success: true, data: FILE_IMPORTS[id] } : { success: false }
    )),
    typingAnalyticsEvent: vi.fn(async (event: unknown) => { outputs.events.push(JSON.stringify(event)) }),
    typingAnalyticsFlush: vi.fn(async (uid: string) => { outputs.flushes.push(uid) }),
    typingRunLogSave: vi.fn(async (uid: string, log: unknown) => { outputs.logs.push([uid, JSON.stringify(log)]) }),
  } as unknown as typeof window.vialAPI

  const history: TypingTestResult[] = []
  const runLogs = new Map(Object.entries(s.runLogs ?? {}))
  const cache = createMistakeProfileCache()
  const fixed: Fixed = {
    history,
    getMistakeProfile: (language, inputMethod, settings) => cache.get(s.history ?? history, runLogs, language, inputMethod, settings),
    onSave: (r) => { outputs.results.push(JSON.stringify(r)) },
    onRename: (date, name) => { outputs.renames.push([date, name]) },
    savedMemoryRef: { current: undefined },
    onMemoryChangeRef: { current: undefined },
  }
  fixed.onMemoryChangeRef.current = (m) => { fixed.savedMemoryRef.current = m; outputs.memoryCleared++ }

  draws = []
  ids = []
  outputs = emptyOutputs()
  const hook = renderHook(() => useHarness(s, fixed))
  const driver = new Driver(s, hook.result, fixed)
  driver.init()
  await s.run(driver)
  hook.unmount()
  cleanup()
  globalThis.setInterval = setIntervalFake
  Math.random = original
  vi.useRealTimers()
  const { run: _run, history: h, runLogs: logs, ...setup } = s
  // What Weak Spot reads from the logs of the run typed for it.
  const intervals = s.name === 'direct-timing'
    ? driver.steps.flatMap((step) => (step.out as Outputs).logs)
      .map(([, log]) => [...extractTokenIntervals(JSON.parse(log), 'direct')])
    : undefined
  return { ...setup, history: h ?? [], runLogs: logs ?? {}, steps: driver.steps, intervals }
}

it('records whole runs', async () => {
  const out = process.env.PTT_RUNS_OUT
  if (!out) return
  const scenarios = []
  for (const s of [...SCRIPTED, ...randomScenarios()]) scenarios.push(await runScenario(s))
  const data = {
    tz: process.env.PTT_TZ,
    languages: LANGUAGES,
    tatoeba: TATOEBA,
    fileImports: FILE_IMPORTS,
    keymap: keymapEntries(),
    keyboard: KEYBOARD,
    scenarios,
    history: await recordHistory(),
    heatmap: await recordHeatmap(),
  }
  writeFileSync(out, gzipSync(JSON.stringify(data), { level: 9 }))
  const count = scenarios.reduce<number>((n, s) => n + (s as { steps: unknown[] }).steps.length, 0)
  process.stdout.write(`recorded ${scenarios.length} runs, ${count} events\n`)
}, 600_000)
