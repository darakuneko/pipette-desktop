// SPDX-License-Identifier: GPL-2.0-or-later
// What a read gives of a settings file and what a patch writes back: a value
// that does not validate reads as absent by itself and stays in the file.

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import {
  isValidPatch,
  needsDefaults,
  newSettingsBase,
  normalizePipetteSettings,
  parseSettingsObject,
  patchedSettings,
} from '../pipette-settings-normalize'
import { DEFAULT_ANALYZE_FILTERS } from '../analyze-filter-defaults'
import { DEFAULT_GOAL_DAYS, DEFAULT_PIPETTE_SETTINGS, type PipetteSettingsPatch } from '../types/pipette-settings'

const T = '2026-10-16T12:00:00.000Z'
const DEFAULTS = newSettingsBase({ defaultKeyboardLayout: 'dvorak', defaultAutoAdvance: false })

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['Date'] })
  vi.setSystemTime(new Date(T))
})

afterEach(() => {
  vi.useRealTimers()
})

const RESULT = {
  date: '2026-01-01T00:00:00.000Z', wpm: 50, accuracy: 90, wordCount: 10,
  correctChars: 50, incorrectChars: 1, durationSeconds: 15,
}

/** Every field, in the order a write stores them. */
const FULL = {
  _rev: 1,
  keyboardLayout: 'jis',
  autoAdvance: false,
  layerPanelOpen: true,
  basicViewType: 'jis',
  splitKeyMode: 'flat',
  quickSelect: true,
  keymapScale: 1.2,
  keyEditorZoom: 120,
  layerNames: ['Base', 'Fn', 'Num', 'Sym'],
  typingTestResults: [RESULT],
  typingTestConfig: { mode: 'words' },
  typingTestMonkeytypeConfig: { mode: 'time' },
  typingTestLanguage: 'english',
  typingTestViewOnly: true,
  typingTestViewOnlyWindowSize: { width: 1, height: 2 },
  typingTestViewOnlyAlwaysOnTop: true,
  typingTestViewOnlyOpacity: 0.8,
  typingTestMemory: { textId: 't' },
  typingTestDisplayLines: 4,
  typingTestFontSize: 24,
  typingTestHideKeymap: true,
  typingTestHideStatsRow: true,
  typingTestHideControls: true,
  typingTestSaveUnnamed: false,
  typingTestComparisonBaselines: { k: { kind: 'best' } },
  typingTestSettingsPanelOpen: false,
  typingRecordEnabled: true,
  typingSyncSpanDays: 7,
  viewMode: 'typingTest',
  analyze: { goalDays: 3 },
  viewMatrix: { '0,0': { row: 0, col: 1 } },
  viewMatrixWires: true,
  layerHoverPreview: false,
  layerHoverPreviewDelayMs: 100,
  layerHoverAutoSwitch: true,
  layerHoverAutoSwitchMs: 500,
  entryHoverPreview: false,
  keycodeTabOrder: ['basic'],
}

type Field = keyof typeof FULL

/** One invalid value of each field. */
const INVALID: Record<Field, unknown> = {
  _rev: 2,
  keyboardLayout: 5,
  autoAdvance: 'yes',
  layerPanelOpen: 'yes',
  basicViewType: 'huge',
  splitKeyMode: 'thirds',
  quickSelect: 1,
  keymapScale: 9,
  keyEditorZoom: 9,
  layerNames: 'Base',
  typingTestResults: 'none',
  typingTestConfig: [],
  typingTestMonkeytypeConfig: 'time',
  typingTestLanguage: 3,
  typingTestViewOnly: 'yes',
  typingTestViewOnlyWindowSize: { width: 'wide', height: 2 },
  typingTestViewOnlyAlwaysOnTop: 'yes',
  typingTestViewOnlyOpacity: 'half',
  typingTestMemory: 'x',
  typingTestDisplayLines: 'four',
  typingTestFontSize: 'big',
  typingTestHideKeymap: 'yes',
  typingTestHideStatsRow: 'yes',
  typingTestHideControls: 'yes',
  typingTestSaveUnnamed: 'yes',
  typingTestComparisonBaselines: [],
  typingTestSettingsPanelOpen: 'yes',
  typingRecordEnabled: 'yes',
  typingSyncSpanDays: 2,
  viewMode: 'split',
  analyze: 'none',
  viewMatrix: [],
  viewMatrixWires: 'yes',
  layerHoverPreview: 'yes',
  layerHoverPreviewDelayMs: '300',
  layerHoverAutoSwitch: 'yes',
  layerHoverAutoSwitchMs: true,
  entryHoverPreview: 'yes',
  keycodeTabOrder: 'basic',
}

function read(stored: unknown): Record<string, unknown> {
  return { ...normalizePipetteSettings(stored as Record<string, unknown>, DEFAULTS) }
}

/** The file after `patch`, as a later read of its text sees it. */
function write(stored: Record<string, unknown> | null, patch: Record<string, unknown>): Record<string, unknown> {
  return JSON.parse(JSON.stringify(patchedSettings(stored, patch as PipetteSettingsPatch, DEFAULTS))) as Record<string, unknown>
}

describe.each(Object.keys(FULL) as Field[])('an invalid %s', (name) => {
  const stored = { ...FULL, [name]: INVALID[name] }
  const fallback: Partial<Record<Field, unknown>> = {
    _rev: 1, keyboardLayout: 'dvorak', autoAdvance: false, layerNames: [],
  }

  it('reads as absent and leaves every other field readable', () => {
    expect(read(stored)).toEqual({ ...FULL, [name]: fallback[name] })
  })

  it('stays in the file after a patch of another field', () => {
    const patch = name === 'quickSelect' ? { typingRecordEnabled: false } : { quickSelect: false }
    expect(write(stored, patch)).toEqual({ ...stored, ...patch, _updatedAt: T })
  })
})

describe('parseSettingsObject', () => {
  it.each(['not json', '[]', '[1]', '"x"', '5', 'true', 'null', ''])('is null for %j', (text) => {
    expect(parseSettingsObject(text)).toBeNull()
  })

  it('takes every JSON object', () => {
    expect(parseSettingsObject('{}')).toEqual({})
  })
})

describe('required fields', () => {
  it('reads an empty object as the defaults', () => {
    expect(needsDefaults({})).toBe(true)
    expect(read({})).toEqual({ _rev: 1, keyboardLayout: 'dvorak', autoAdvance: false, layerNames: [] })
  })

  it('needs no defaults when both are readable', () => {
    expect(needsDefaults(FULL)).toBe(false)
    expect(needsDefaults({ ...FULL, autoAdvance: 1 })).toBe(true)
  })

  it('fills a missing one in on write', () => {
    expect(write({}, { quickSelect: true })).toEqual({
      _rev: 1, keyboardLayout: 'dvorak', autoAdvance: false, quickSelect: true, layerNames: [], _updatedAt: T,
    })
  })

  it('keeps an invalid one on write until a patch sets it', () => {
    const stored = { keyboardLayout: 5, autoAdvance: 'x' }
    expect(write(stored, { quickSelect: true })).toMatchObject(stored)
    expect(write(stored, { keyboardLayout: 'jis' })).toMatchObject({ keyboardLayout: 'jis', autoAdvance: 'x' })
  })

  it('starts a new file from the shared defaults when the config holds odd ones', () => {
    const odd = { defaultKeyboardLayout: 3, defaultAutoAdvance: 'yes' } as unknown as Parameters<typeof newSettingsBase>[0]
    expect(newSettingsBase(odd)).toEqual(DEFAULT_PIPETTE_SETTINGS)
  })
})

describe('writing', () => {
  it('keeps the bytes of a valid file but for _updatedAt', () => {
    const file = JSON.stringify({ ...FULL, _updatedAt: '2025-01-01T00:00:00.000Z' })
    const out = JSON.stringify(patchedSettings(parseSettingsObject(file), { _rev: 1, quickSelect: true }, DEFAULTS))
    expect(out).toBe(JSON.stringify({ ...FULL, _updatedAt: T }))
  })

  it('keeps a stored _rev the renderer sends over', () => {
    const stored = { ...FULL, _rev: 2 }
    expect(write(stored, { _rev: 1, quickSelect: false })).toMatchObject({ _rev: 2, quickSelect: false })
    expect(read(stored)._rev).toBe(1)
  })

  it('puts unknown keys after the known ones, in their order', () => {
    const out = write({ zeta: 1, keyboardLayout: 'q', alpha: 2, autoAdvance: true }, { quickSelect: true })
    expect(Object.keys(out)).toEqual(['_rev', 'keyboardLayout', 'autoAdvance', 'quickSelect', 'layerNames', 'zeta', 'alpha', '_updatedAt'])
  })

  it('keeps unknown keys at every level, and reads none at the top', () => {
    const stored = {
      ...FULL,
      newTop: 1,
      analyze: {
        newAnalyze: 2,
        filters: {
          newFilters: 3,
          heatmap: { newHeatmap: 4 },
          activity: { newActivity: 5, calendar: { newCalendar: 6 } },
        },
      },
    }
    expect(read(stored)).not.toHaveProperty('newTop')
    expect(read(stored).analyze).toEqual(stored.analyze)
    // A writer that drops what it does not know of the sections.
    const out = write(stored, { analyze: { filters: DEFAULT_ANALYZE_FILTERS } })
    expect(out).toMatchObject({ newTop: 1, analyze: {
      newAnalyze: 2,
      filters: {
        newFilters: 3,
        heatmap: { newHeatmap: 4 },
        activity: { newActivity: 5, calendar: { newCalendar: 6 } },
      },
    } })
  })

  it('removes a field patched with null', () => {
    expect(write(FULL, { typingTestMemory: null, viewMatrix: null })).not.toHaveProperty('typingTestMemory')
    expect(write(FULL, { viewMatrix: null })).not.toHaveProperty('viewMatrix')
  })
})

const ODD_ENTRIES = {
  viewMatrix: { '0,0': { row: 0, col: 0 }, '0,1': { row: -1, col: 0 } },
  typingTestComparisonBaselines: { a: { kind: 'best' }, b: { kind: 'median' } },
  keycodeTabOrder: ['basic', 3, 'user'],
  layerNames: ['Base', 7, 'Num'],
  typingTestResults: [RESULT, { date: 'x' }],
  analyze: {
    fingerAssignments: { '0,0': 'left-index', '0,1': 'tail' },
    goalHistory: [{ days: 0, keystrokes: 1, effectiveFrom: T }, { days: 1, keystrokes: 1, effectiveFrom: T }],
  },
}

describe('one odd entry of a collection', () => {
  const stored = { ...FULL, ...ODD_ENTRIES }

  it('reads as absent by itself', () => {
    expect(read(stored)).toMatchObject({
      viewMatrix: { '0,0': { row: 0, col: 0 } },
      typingTestComparisonBaselines: { a: { kind: 'best' } },
      keycodeTabOrder: ['basic', 'user'],
      layerNames: ['Base', '', 'Num'],
      typingTestResults: [RESULT],
      analyze: {
        fingerAssignments: { '0,0': 'left-index' },
        goalHistory: [{ days: 1, keystrokes: 1, effectiveFrom: T }],
      },
    })
    expect(read(stored).viewMatrix).not.toHaveProperty('0,1')
  })

  it('stays when the writer writes back what it read', () => {
    const seen = read(stored)
    const patch = Object.fromEntries(Object.keys(ODD_ENTRIES).map((key) => [key, seen[key]]))
    expect(isValidPatch(patch as PipetteSettingsPatch)).toBe(true)
    expect(write(stored, patch)).toEqual({ ...stored, _updatedAt: T })
  })

  it('stays when the collection is patched with null', () => {
    const out = write(stored, { viewMatrix: null, keycodeTabOrder: null })
    expect(out.viewMatrix).toEqual({ '0,1': { row: -1, col: 0 } })
    expect(out.keycodeTabOrder).toEqual([3])
  })

  it('stays when another layer is renamed', () => {
    expect(write(stored, { layerNames: ['Main', '', 'Num'] }).layerNames).toEqual(['Main', 7, 'Num'])
    expect(write(stored, { layerNames: ['Base', 'Fn', 'Num'] }).layerNames).toEqual(['Base', 'Fn', 'Num'])
  })
})

describe('an odd goal', () => {
  const stored = { ...FULL, analyze: { goalDays: 'ten', goalKeystrokes: 500 } }

  it('stays while the writer sends the default shown for it', () => {
    const out = write(stored, { analyze: { goalDays: DEFAULT_GOAL_DAYS, goalKeystrokes: 2000 } })
    expect(out.analyze).toEqual({ goalDays: 'ten', goalKeystrokes: 2000 })
  })

  it('is replaced by another value', () => {
    expect(write(stored, { analyze: { goalDays: 4 } }).analyze).toEqual({ goalDays: 4, goalKeystrokes: 500 })
  })
})

describe('isValidPatch', () => {
  it.each(Object.keys(FULL) as Field[])('refuses an invalid %s', (name) => {
    expect(isValidPatch({ [name]: INVALID[name] } as PipetteSettingsPatch)).toBe(false)
  })

  it('takes a valid value of every field', () => {
    expect(isValidPatch(FULL as unknown as PipetteSettingsPatch)).toBe(true)
  })

  it.each<[string, Record<string, unknown>]>([
    ['a layer name', { layerNames: ['a', 1] }],
    ['a result', { typingTestResults: [RESULT, { date: 'x' }] }],
    ['a baseline', { typingTestComparisonBaselines: { a: { kind: 'median' } } }],
    ['a view matrix cell', { viewMatrix: { '0,0': { row: -1, col: 0 } } }],
    ['a tab id', { keycodeTabOrder: [1] }],
    ['a finger', { analyze: { fingerAssignments: { '0,0': 'tail' } } }],
    ['a filter', { analyze: { filters: { heatmap: { normalization: 'zScore' } } } }],
    ['a calendar value', { analyze: { compareFilters: { activity: { calendar: { monthsToShow: 2 } } } } }],
    ['a null keyboardLayout', { keyboardLayout: null }],
    ['a null autoAdvance', { autoAdvance: null }],
  ])('refuses %s', (_name, patch) => {
    expect(isValidPatch(patch as PipetteSettingsPatch)).toBe(false)
  })

  it('takes null, undefined and unknown keys', () => {
    expect(isValidPatch({ layerNames: null, viewMode: null, quickSelect: undefined, later: 1 } as PipetteSettingsPatch)).toBe(true)
  })
})
