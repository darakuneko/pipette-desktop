// SPDX-License-Identifier: GPL-2.0-or-later
// What the TypeScript rules of a keyboard's settings file read and write, for
// src-tauri/crates/pipette-keyboard-data/tests/settings.rs.
// pipette-keyboard-data.ts runs it; alone:
//
//   npx tsx scripts/port-goldens/pipette-keyboard-data-settings.ts [source-root]
//
// `source-root` is the checkout the rules are imported from, this one by
// default.

import { existsSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { fixClock, ROOT, write } from './pipette-keyboard-data-common'

type Json = Record<string, unknown>

/** The exports of pipette-settings-normalize.ts that are recorded. */
interface Rules {
  isValidPatch(patch: Json): boolean
  needsDefaults(stored: Json): boolean
  newSettingsBase(config: unknown): Json
  normalizePipetteSettings(stored: Json, defaults?: Json): Json
  parseSettingsObject(raw: string): Json | null
  patchedSettings(stored: Json | null, patch: Json, defaults?: Json): Json
}

const from = resolve(process.argv[2] ?? ROOT)
if (!existsSync(join(from, 'src/shared/settings-rules.ts'))) {
  process.stderr.write(`kept settings.json: ${from} has no src/shared/settings-rules.ts\n`)
  process.exit(0)
}

/** Mid month, so that every time zone has the same current month. */
const NOW = Date.UTC(2026, 6, 15, 12)
// Before the imports: the default filters take the current month when their
// module loads.
fixClock(NOW)

const load = (path: string): Promise<unknown> => import(join(from, 'src', path))
const rules = await load('shared/pipette-settings-normalize') as Rules
const { DEFAULT_ANALYZE_FILTERS } = await load('shared/analyze-filter-defaults') as { DEFAULT_ANALYZE_FILTERS: Json }
const { DEFAULT_GOAL_DAYS, DEFAULT_GOAL_KEYSTROKES } = await load('shared/types/pipette-settings') as Record<string, number>
const { validateIpcPrefs } = await load('renderer/hooks/device-prefs-validate') as {
  validateIpcPrefs: (data: unknown, ...defaults: unknown[]) => unknown
}

function settingsInputs(): unknown[] {
  const base = { _rev: 1, keyboardLayout: 'qwerty', autoAdvance: true, layerNames: [] }
  const analyze = {
    fingerAssignments: { '0,0': 'left-index' }, goalDays: 10, goalKeystrokes: 1000, showBenchmark: false,
    goalHistory: [{ days: 1, keystrokes: 2, effectiveFrom: '2026-01-01T00:00:00.000Z' }],
    filters: {
      deviceScopes: ['own'], appScopes: ['a'], filterDimension: 'app',
      heatmap: { selectedLayers: [0], groups: [[0, 1]], frequentUsedN: 5, mode: 'count' },
      wpm: { granularity: 'auto', minActiveMs: 1 }, interval: { unit: 'ms' },
      activity: { calendar: { monthsToShow: 3, endMonthIso: '2026-12' } }, layer: { baseLayer: 0 },
      ergonomics: { period: 'week' }, bigrams: { gram: 3 }, layoutComparison: { targetLayoutId: null },
    },
  }
  const full = {
    ...base,
    keyboardLayout: 'dvorak', layerPanelOpen: false, basicViewType: 'keyboard', splitKeyMode: 'flat', quickSelect: true,
    keymapScale: 1.25, keyEditorZoom: 130.4, layerNames: ['a', '日本'], typingTestLanguage: 'english',
    typingTestResults: [
      { date: 'd', wpm: 1, accuracy: 2, mistakes: { a: 1, b: 2 }, kspcKeystrokes: 3, kspcChars: 2, holdSumMs: 1.5, holdSamples: 1,
        errorSubstitutions: 0, errorOmissions: 1, errorInsertions: 2, errorTargetChars: 3, weakSpotTrainingMode: true,
        weakSpotSettings: { missThreshold: 7, slownessRatio: 1, stallRate: 1, stallMultiple: 1, minTimingSamples: 1, missWindow: 'all', decayHalfLifeDays: 'none', biasRatio: 1, more: 1 }, unknown: 'kept' },
      { date: 'd', wpm: 1, accuracy: 2, mistakes: {}, kspcKeystrokes: 3, holdSumMs: -1, holdSamples: 0, errorTargetChars: 3, weakSpotTrainingMode: 1, weakSpotSettings: {} },
      { date: 'd', wpm: 1, accuracy: 2, mistakes: { a: 'x' }, kspcKeystrokes: null, weakSpotTrainingMode: true, weakSpotSettings: { missThreshold: 1 } },
      { date: 1, wpm: 1, accuracy: 2 }, null, 5, { date: 'e', wpm: 1, accuracy: 2, name: 'n', later: { a: 1 }, mistakes: { q: 1 } },
    ],
    typingTestConfig: { mode: 'words', wordCount: 30, punctuation: true, numbers: false, romajiInput: true, weakSpotTrainingMode: true,
      romaji: { caseStyle: 'upper', guideStyles: ['hepburn', 'kunrei', 'x'], disabledStyles: ['kunrei', 'hepburn', 'c'], guideWordCount: 2, lineEndEnter: false, inputMethod: 'kana' },
      weakSpot: { missThreshold: 5, stallRate: 0.3, biasRatio: 0.55, missWindow: 'all', decayHalfLifeDays: 7 } },
    typingTestMonkeytypeConfig: { mode: 'time', duration: 15, punctuation: false, numbers: true },
    typingTestViewOnly: false, typingTestViewOnlyWindowSize: { width: 1, height: 2, x: 1 }, typingTestViewOnlyAlwaysOnTop: true,
    typingTestViewOnlyOpacity: 0.1,
    typingTestMemory: { textId: 't', currentWordIndex: 1, currentInput: '', wordResults: [{ word: 'a', typed: 'a', correct: true, extra: 1 }],
      correctChars: 1, incorrectChars: 0, elapsedMs: 10, wpmHistory: [1, 'x', 2], totalKeystrokes: 1, confirmedChars: 1, kspcUncomputable: false, runId: 'r' },
    typingTestDisplayLines: 11.5, typingTestFontSize: 25, typingTestHideKeymap: true, typingTestHideStatsRow: true,
    typingTestHideControls: true, typingTestSaveUnnamed: false, typingTestComparisonBaselines: { a: { kind: 'pinned', pinnedDate: 'd' } },
    typingTestSettingsPanelOpen: false, typingRecordEnabled: true, typingSyncSpanDays: 7, viewMode: 'typingView', analyze,
    viewMatrix: { '0,0': { row: 1, col: 2 } }, viewMatrixWires: true, layerHoverPreview: false, layerHoverPreviewDelayMs: 2500.5,
    layerHoverAutoSwitch: true, layerHoverAutoSwitchMs: 1, entryHoverPreview: false, keycodeTabOrder: ['a', 'b', 'a'],
    _updatedAt: '2025-01-01T00:00:00.000Z', unknownField: 1,
  }
  const inputs: unknown[] = [null, 0, 'x', [], {}, base, full, { keyboardLayout: 'q', autoAdvance: false }, { keyboardLayout: '' }, { autoAdvance: 1 }]
  for (const key of Object.keys(full)) {
    for (const value of [null, 0, 1.5, -1, 100, '', 'x', 'list', 'editor', 'split', true, [], [1], ['a'], {}, { a: 1 }]) {
      inputs.push({ ...base, [key]: value })
    }
  }
  for (const key of Object.keys(analyze)) {
    for (const value of [null, 0, 1, 'x', [], {}, [{}]]) inputs.push({ ...base, analyze: { [key]: value } })
  }
  for (const [key, section] of Object.entries(analyze.filters)) {
    for (const value of [null, 1, 'x', [], {}, ['own', 'all'], ['all'], [{ kind: 'hash', machineHash: 'h' }], [{ kind: 'hash', machineHash: '' }], [1]]) {
      inputs.push({ ...base, analyze: { filters: { [key]: value } } })
    }
    if (typeof section === 'object' && section !== null && !Array.isArray(section)) {
      for (const field of Object.keys(section)) {
        for (const value of [null, 0, -1, 1.5, 'x', '2026-13', [], {}]) {
          inputs.push({ ...base, analyze: { filters: { [key]: { [field]: value } } } })
        }
      }
    }
  }
  for (const cell of [null, [], {}, { row: -1, col: 0 }, { row: 0, col: 1.5 }]) inputs.push({ ...base, viewMatrix: { '0,0': cell } })
  inputs.push({ ...base, viewMatrix: { x: { row: 0, col: 0 } } }, { ...base, analyze: { fingerAssignments: { x: 'left-index' } } },
    { ...base, analyze: { goalHistory: [{ days: 1, keystrokes: 1, effectiveFrom: 'never' }] } })
  const configs: unknown[] = [
    null, [], {}, { mode: 'viewOnly' }, { mode: 'words' }, { mode: 'words', wordCount: 0, punctuation: true, numbers: true },
    { mode: 'time', duration: 1.5, punctuation: true, numbers: true }, { mode: 'quote', quoteLength: 'all', romajiInput: true },
    { mode: 'quote', quoteLength: 'x' }, { mode: 'fileImport', textId: 'a', romajiInput: false, romaji: { guideLineCount: 4 } },
    { mode: 'fileImport', textId: '' }, { mode: 'tatoeba', language: 'ja' },
    { mode: 'tatoeba', language: 'ja', pattern: 'time', lineCount: 0, duration: 60, romaji: { guideLineCount: 0, guideWordCount: 3 } },
    { mode: 'words', wordCount: 1, punctuation: true, numbers: true, weakSpot: {}, romaji: { caseStyle: 'x' } },
  ]
  for (const config of configs) {
    inputs.push({ ...base, typingTestConfig: config }, { ...base, typingTestMonkeytypeConfig: config })
  }
  for (const [key, value] of Object.entries(full.typingTestMemory)) {
    for (const bad of [null, -1, '', [], [{}]]) {
      inputs.push({ ...base, typingTestMemory: { ...full.typingTestMemory, [key]: bad === value ? 0 : bad } })
    }
  }
  return inputs
}

/** A file with a value this version does not know in each section, and
 *  properties it does not know at each level. */
function oddSettings(): unknown {
  const filters = {
    deviceScopes: ['own', 'all'], appScopes: ['a', 1], filterDimension: 'window',
    heatmap: { selectedLayers: [0], normalization: 'zScore', mode: 'count', later: 1 },
    wpm: { viewMode: 'byFinger', minActiveMs: 5 }, interval: { unit: 'min' },
    activity: { metric: 'errors', calendar: { monthsToShow: 2, endMonthIso: '2026-12', later: 2 } },
    layer: { baseLayer: -1 }, ergonomics: { period: 'year' }, bigrams: { gram: 4, topLimit: 3 },
    layoutComparison: { sourceLayoutId: 7 }, later: { a: [1] },
  }
  return {
    _rev: 2, keyboardLayout: 'dvorak', autoAdvance: 'yes', layerPanelOpen: false, basicViewType: 'abnt',
    splitKeyMode: 'thirds', quickSelect: 1, keymapScale: 3, keyEditorZoom: 20,
    layerNames: ['Base', 5, 'Fn'], typingTestResults: { a: 1 }, typingTestConfig: [1],
    typingTestViewOnlyWindowSize: { width: 'w', height: 1 }, typingSyncSpanDays: 14, viewMode: 'split',
    analyze: {
      fingerAssignments: { '0,0': 'sixth', '0,1': 'left-index' }, goalDays: 0, goalKeystrokes: 100,
      goalHistory: [
        { days: 1, keystrokes: 1, effectiveFrom: 'never' },
        { days: 2, keystrokes: 2, effectiveFrom: '2026-01-01T00:00:00.000Z' },
      ],
      filters, compareFilters: { heatmap: { aggregateMode: 'word' } }, showBenchmark: 'no', later: true,
    },
    typingTestComparisonBaselines: { a: { kind: 'later' }, b: { kind: 'best' } },
    viewMatrix: { x: { row: 0, col: 0 }, '0,0': { row: 1, col: 1 } }, layerHoverPreviewDelayMs: '1',
    keycodeTabOrder: ['a', 2],
    laterFeature: { nested: [null, 1.5] },
    _updatedAt: '2025-01-01T00:00:00.000Z',
  }
}

const isObject = (value: unknown): value is Json =>
  typeof value === 'object' && value !== null && !Array.isArray(value)

/** The app config of the writes. */
const CONFIG = { defaultKeyboardLayout: 'dvorak', defaultAutoAdvance: false }

/** What the renderer takes for a keyboard without its own value, with the two
 *  of CONFIG. */
const DEFAULTS = [CONFIG.defaultKeyboardLayout, CONFIG.defaultAutoAdvance, false, 'jis', 'flat', true]

/** What the shim reads of `stored` (src/tauri-shim/api/settings.ts). */
function read(stored: Json): Json {
  return rules.normalizePipetteSettings(stored, rules.needsDefaults(stored) ? rules.newSettingsBase(CONFIG) : undefined)
}

/** What the shim writes for `patch` over the file `text`, null without one. */
function written(text: string | null, patch: Json): string {
  const stored = text === null ? null : rules.parseSettingsObject(text)
  const defaults = stored && !rules.needsDefaults(stored) ? undefined : rules.newSettingsBase(CONFIG)
  return JSON.stringify(rules.patchedSettings(stored, patch, defaults))
}

interface Write {
  file: number
  patch: Json
  valid: boolean
  result: string
}

/** The texts of the stored files, null for one that is not there. */
const files: (string | null)[] = []
const writes: Write[] = []

function file(stored: unknown): number {
  files.push(stored === null ? null : typeof stored === 'string' ? stored : JSON.stringify(stored))
  return files.length - 1
}

function patchFile(at: number, patch: Json): void {
  const sent = JSON.parse(JSON.stringify(patch)) as Json
  const valid = rules.isValidPatch(sent)
  writes.push({ file: at, patch: sent, valid, result: written(files[at], sent) })
}

// --- Stored files and patches ---

const FIELDS = Object.keys(rules.normalizePipetteSettings({}))

const RESULT = { date: '2026-01-01T00:00:00.000Z', wpm: 50, accuracy: 90, name: 'one', later: { a: 1, b: 2 }, mistakes: { a: 1 } }

const FULL: Json = {
  _rev: 1, keyboardLayout: 'jis', autoAdvance: false, layerPanelOpen: true, basicViewType: 'jis', splitKeyMode: 'flat',
  quickSelect: true, keymapScale: 1.2, keyEditorZoom: 120, layerNames: ['Base', 'Fn', 'Num', 'Sym'],
  typingTestResults: [RESULT], typingTestConfig: { mode: 'words', wordCount: 30, punctuation: false, numbers: false },
  typingTestMonkeytypeConfig: { mode: 'time', duration: 15, punctuation: false, numbers: false },
  typingTestLanguage: 'english', typingTestViewOnly: true, typingTestViewOnlyWindowSize: { width: 1, height: 2 },
  typingTestViewOnlyAlwaysOnTop: true, typingTestViewOnlyOpacity: 0.8, typingTestMemory: { textId: 't' },
  typingTestDisplayLines: 4, typingTestFontSize: 24, typingTestHideKeymap: true, typingTestHideStatsRow: true,
  typingTestHideControls: true, typingTestSaveUnnamed: false, typingTestComparisonBaselines: { k: { kind: 'best' } },
  typingTestSettingsPanelOpen: false, typingRecordEnabled: true, typingSyncSpanDays: 7, viewMode: 'typingTest',
  analyze: { goalDays: 3, filters: { wpm: { minActiveMs: 5 }, later: 1 } }, viewMatrix: { '0,0': { row: 0, col: 1 } },
  viewMatrixWires: true, layerHoverPreview: false, layerHoverPreviewDelayMs: 100, layerHoverAutoSwitch: true,
  layerHoverAutoSwitchMs: 500, entryHoverPreview: false, keycodeTabOrder: ['basic'],
}

/** One invalid value of each field. */
const INVALID: Json = {
  _rev: 2, keyboardLayout: 5, autoAdvance: 'yes', layerPanelOpen: 'yes', basicViewType: 'huge', splitKeyMode: 'thirds',
  quickSelect: 1, keymapScale: 9, keyEditorZoom: 9, layerNames: 'Base', typingTestResults: 'none', typingTestConfig: [],
  typingTestMonkeytypeConfig: 'time', typingTestLanguage: 3, typingTestViewOnly: 'yes',
  typingTestViewOnlyWindowSize: { width: 'wide', height: 2 }, typingTestViewOnlyAlwaysOnTop: 'yes',
  typingTestViewOnlyOpacity: 'half', typingTestMemory: 'x', typingTestDisplayLines: 'four', typingTestFontSize: 'big',
  typingTestHideKeymap: 'yes', typingTestHideStatsRow: 'yes', typingTestHideControls: 'yes', typingTestSaveUnnamed: 'yes',
  typingTestComparisonBaselines: [], typingTestSettingsPanelOpen: 'yes', typingRecordEnabled: 'yes', typingSyncSpanDays: 2,
  viewMode: 'split', analyze: 'none', viewMatrix: [], viewMatrixWires: 'yes', layerHoverPreview: 'yes',
  layerHoverPreviewDelayMs: '300', layerHoverAutoSwitch: 'yes', layerHoverAutoSwitchMs: true, entryHoverPreview: 'yes',
  keycodeTabOrder: 'basic',
}

/** Odd entries in every collection, and odd values inside the configs. */
const ODD_ENTRIES: Json = {
  ...FULL,
  viewMatrix: { '0,0': { row: 0, col: 0 }, '0,1': { row: -1, col: 0 }, '0,2': { row: 1, col: 1 } },
  typingTestComparisonBaselines: { a: { kind: 'best' }, b: { kind: 'median' }, c: { kind: 'off' } },
  keycodeTabOrder: ['basic', 3, 'user', null],
  layerNames: ['Base', 7, 'Num'],
  typingTestResults: [
    { date: 'bad' }, RESULT, 5, { date: 'two', wpm: 1, accuracy: 1, name: 'n' },
    { date: 'twin', wpm: 1, accuracy: 1, later: 1 }, { date: 'twin', wpm: 2, accuracy: 2, later: 2 },
  ],
  typingTestConfig: {
    mode: 'words', wordCount: 'many', punctuation: 1, later: { x: 1 }, weakSpotTrainingMode: 'on', romajiInput: true,
    romaji: { caseStyle: 'title', guideStyles: ['x', 'hepburn', 7], disabledStyles: 'kunrei', guideLineCount: 9, inputMethod: 'kana', guideWordCount: 'two', later: 1 },
    weakSpot: { missThreshold: 4, stallRate: 0.3, later: 2 },
  },
  typingTestMonkeytypeConfig: { mode: 5, romaji: 'x', weakSpot: null, quoteLength: 'short' },
  analyze: {
    fingerAssignments: { '0,0': 'left-index', '0,1': 'tail', x: 'left-index' },
    goalDays: 'ten', goalKeystrokes: -1,
    goalHistory: [{ days: 0, keystrokes: 1, effectiveFrom: '2026-01-01' }, { days: 1, keystrokes: 1, effectiveFrom: '2026-01-02' }],
    filters: {
      deviceScopes: ['own', 'all'], appScopes: ['a', 1], filterDimension: 'window',
      heatmap: { selectedLayers: [-1], normalization: 'zScore', later: 1 }, wpm: 'all', interval: null,
      activity: { metric: 'errors', calendar: { monthsToShow: 2, endMonthIso: '2026-13', later: 2 } },
      layer: { baseLayer: -1 }, ergonomics: { period: 'year' }, bigrams: { gram: 4, topLimit: 3 },
      layoutComparison: { sourceLayoutId: 7, targetLayoutId: 7 }, later: { a: [1] },
    },
    compareFilters: 'none', showBenchmark: 'no', later: true,
  },
}

/** Unknown keys, some of them array indexes, between the known ones. */
const SHUFFLED = '{"zeta":1,"_updatedAt":"2025-01-01T00:00:00.000Z","layerNames":["a"],"10":true,"autoAdvance":true,' +
  '"__proto__":{"a":1},"2":null,"keyboardLayout":"q","alpha":2,"viewMode":null,"_rev":5}'

const WRITE_FILTERS: Json = {
  ...DEFAULT_ANALYZE_FILTERS,
  appScopes: ['b'], filterDimension: 'typingTest',
  heatmap: { ...DEFAULT_ANALYZE_FILTERS.heatmap as Json, normalization: 'perHour', selectedLayers: [1, 2] },
  activity: { metric: 'wpm', view: 'calendar', calendar: { normalization: 'shareOfTotal', monthsToShow: 12, endMonthIso: '2026-01' } },
  layoutComparison: { sourceLayoutId: 'dvorak', targetLayoutId: 'colemak' },
}

const RENDERER_ANALYZE: Json = {
  filters: DEFAULT_ANALYZE_FILTERS, compareFilters: DEFAULT_ANALYZE_FILTERS,
  goalDays: DEFAULT_GOAL_DAYS, goalKeystrokes: DEFAULT_GOAL_KEYSTROKES,
}

const CONFIGS: Json[] = [
  { mode: 'time', duration: 30, punctuation: false, numbers: false },
  {
    mode: 'words', wordCount: 10, punctuation: true, numbers: false, romajiInput: false,
    romaji: { caseStyle: 'lower', guideStyles: ['kunrei'], lineEndEnter: true },
    weakSpot: { missThreshold: 3 },
  },
  { mode: 'words', wordCount: 10, punctuation: true, numbers: false, romaji: {}, weakSpot: {} },
]

const RESULTS: unknown[][] = [
  [],
  [{ date: 'new', wpm: 2, accuracy: 3 }],
  [
    { date: 'new', wpm: 2, accuracy: 3 }, { date: RESULT.date, wpm: 51, accuracy: 91, later: { a: 9 } },
    { date: 'two', wpm: 1, accuracy: 1 }, { date: 'twin', wpm: 2, accuracy: 2 },
  ],
]

/** One patch of each field: a valid value, an invalid one and null. */
function fieldPatches(): Json[] {
  return [
    ...Object.entries(FULL).map(([name, value]) => ({ [name]: value })),
    ...Object.entries(INVALID).map(([name, value]) => ({ [name]: value })),
    ...FIELDS.map((name) => ({ [name]: null })),
  ]
}

/** Patches the renderer can send, and odd ones it cannot. */
function patches(): Json[] {
  return [
    {}, FULL,
    Object.fromEntries(FIELDS.filter((name) => !['keyboardLayout', 'autoAdvance'].includes(name)).map((name) => [name, null])),
    { newField: 1, quickSelect: false }, { zeta: 2, '7': 'seven', '1': 1 }, { zeta: null, '2': 2 },
    { layerNames: ['Main', '', 'Num'] }, { layerNames: [''] }, { layerNames: ['a', 1] },
    { viewMatrix: { '0,0': { row: 2, col: 2 }, '1,1': { row: 0, col: 0 } } }, { viewMatrix: {} },
    { typingTestComparisonBaselines: { b: { kind: 'best' }, d: { kind: 'average' } } }, { typingTestComparisonBaselines: {} },
    { keycodeTabOrder: ['user', 'basic', 'more'] }, { keycodeTabOrder: [] }, { keycodeTabOrder: [1] },
    ...RESULTS.map((typingTestResults) => ({ typingTestResults })),
    { typingTestResults: [{ date: 'x' }] },
    ...CONFIGS.map((typingTestConfig) => ({ typingTestConfig })),
    ...CONFIGS.map((typingTestMonkeytypeConfig) => ({ typingTestMonkeytypeConfig })),
    { typingTestConfig: { mode: 'words', romaji: { caseStyle: 'title' } } },
    { analyze: {} }, { analyze: null }, { analyze: RENDERER_ANALYZE }, { analyze: { filters: WRITE_FILTERS } },
    { analyze: { compareFilters: DEFAULT_ANALYZE_FILTERS } }, { analyze: { filters: {} } }, { analyze: { filters: null } },
    { analyze: { goalDays: 4 } }, { analyze: { goalDays: null, goalKeystrokes: DEFAULT_GOAL_KEYSTROKES } },
    { analyze: { fingerAssignments: {} } }, { analyze: { fingerAssignments: null } },
    { analyze: { fingerAssignments: { '0,2': 'right-index', '0,0': 'left-pinky' } } },
    { analyze: { goalHistory: [{ days: 1, keystrokes: 1, effectiveFrom: '2026-01-02' }, { days: 2, keystrokes: 2, effectiveFrom: '2026-02-01' }] } },
    { analyze: { goalHistory: [] } }, { analyze: { showBenchmark: true, later: 3 } },
    { analyze: { filters: { heatmap: { normalization: 'zScore' } } } }, { analyze: { goalDays: 0 } },
    { keyboardLayout: 'jis', autoAdvance: true, _rev: 1 },
    // A new invalid entry of each collection.
    { viewMatrix: { '9,9': { row: -1, col: 0 } } }, { typingTestComparisonBaselines: { z: { kind: 'later' } } },
    { keycodeTabOrder: ['basic', 9] }, { layerNames: [9] }, { typingTestResults: [{ date: 9 }] },
    { analyze: { fingerAssignments: { '9,9': 'sixth' } } },
    { analyze: { goalHistory: [{ days: 0, keystrokes: 9, effectiveFrom: 'never' }] } },
    { typingTestConfig: { mode: 'words', romaji: { guideStyles: ['z'] } } },
    { typingTestConfig: { mode: 'words', weakSpot: { stallRate: 9 } } },
  ]
}

/** The patches made from what a file reads as. */
function patchesOf(input: Json, seen: Json): Json[] {
  const readBack = Object.fromEntries(Object.entries(seen).filter(([name, value]) => name !== '_rev' && value !== undefined))
  const out: Json[] = [readBack]
  const text = JSON.stringify(input)
  if ('analyze' in input) out.push({ analyze: RENDERER_ANALYZE })
  if (text.includes('Config')) out.push({ typingTestConfig: CONFIGS[1], typingTestMonkeytypeConfig: CONFIGS[0] })
  if ('typingTestResults' in input) out.push({ typingTestResults: RESULTS[2] })
  out.push(Object.fromEntries(Object.keys(input)
    .filter((name) => !['_rev', 'keyboardLayout', 'autoAdvance'].includes(name))
    .map((name) => [name, null])))
  return out
}

// --- Record ---

interface Read {
  file: number
  read: string
  prefs: unknown
}

const reads: Read[] = []

function readFile(at: number): Json {
  const stored = rules.parseSettingsObject(files[at]!)!
  const seen = read(stored)
  reads.push({ file: at, read: JSON.stringify(seen), prefs: validateIpcPrefs(seen, ...DEFAULTS) })
  return seen
}

for (const input of [...settingsInputs(), oddSettings(), ODD_ENTRIES]) {
  if (!isObject(input)) continue
  const at = file(input)
  for (const patch of patchesOf(input, readFile(at))) patchFile(at, patch)
}

// Every patch over the files of most interest, and those that reach into a
// collection or a section over the others too.
for (const input of [FULL, ODD_ENTRIES, oddSettings()]) {
  const at = file(input)
  readFile(at)
  for (const patch of [...fieldPatches(), ...patches()]) patchFile(at, patch)
}
const others = [{}, { keyboardLayout: 'q', autoAdvance: false }, SHUFFLED,
  { ...ODD_ENTRIES, keyboardLayout: 5, autoAdvance: 'x', layerNames: 'none' }]
for (const input of others) {
  const at = file(input)
  readFile(at)
  for (const patch of patches()) patchFile(at, patch)
}
const none = file(null)
for (const patch of [...fieldPatches(), ...patches()]) if (rules.isValidPatch(patch)) patchFile(none, patch)

write('settings.json', {
  now: NOW,
  defaults: DEFAULTS,
  config: CONFIG,
  analyzeDefaults: { goalDays: DEFAULT_GOAL_DAYS, goalKeystrokes: DEFAULT_GOAL_KEYSTROKES, filters: DEFAULT_ANALYZE_FILTERS },
  files,
  fields: FIELDS,
  notObjects: ['', '{', '[]', '[1]', '"x"', '5', 'true', 'null'].filter((text) => rules.parseSettingsObject(text) === null),
  reads,
  writes,
  newBases: [
    { defaultKeyboardLayout: 'jis', defaultAutoAdvance: false }, { defaultKeyboardLayout: '', defaultAutoAdvance: true },
    {}, { defaultKeyboardLayout: 5, defaultAutoAdvance: 'yes' },
  ].map((config) => ({ config, result: JSON.stringify(rules.newSettingsBase(config)) })),
})
