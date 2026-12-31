// SPDX-License-Identifier: GPL-2.0-or-later
// The content rules of a keyboard's pipette settings file
// (sync/keyboards/{uid}/pipette_settings.json), shared by every process that
// reads or writes one: which values are valid, which fields a read gives and
// in what order, how a patch merges into the stored settings, and what a new
// file starts from. The file I/O stays with the caller
// (src/tauri-shim/api/settings.ts).
//
// Any JSON object is a settings file, also one a newer app wrote. A value that
// does not follow its rule reads as absent by itself and stays in the file
// until the user changes it; so do unknown keys.

import { DEFAULT_ANALYZE_FILTERS } from './analyze-filter-defaults'
import { isFingerType, isPosKey } from './kle/kle-ergonomics'
import { accepts, field, keepUnread, list, map, names, own, readable, records, section, unread, type Rule } from './settings-rules'
import { ANALYZE_FILTER_RULES, isNonNegativeInt, isPositiveInt } from './types/analyze-filters'
import type { AppConfig } from './types/app-config'
import type { PipetteSettings, PipetteSettingsPatch } from './types/pipette-settings'
import {
  DEFAULT_GOAL_DAYS,
  DEFAULT_GOAL_KEYSTROKES,
  DEFAULT_PIPETTE_SETTINGS,
  VIEW_MODES,
  isTypingSyncSpanDays,
  isTypingTestComparisonBaseline,
  isValidTypingTestResult,
} from './types/pipette-settings'
import { TYPING_TEST_CONFIG_RULES } from './typing-test-config-rules'
import { isRecord } from './vil-file'

/** The object a settings file holds, valid or not. */
export type StoredSettings = Record<string, unknown>

type Check = (value: unknown) => boolean

const isString: Check = (v) => typeof v === 'string'
const isBoolean: Check = (v) => typeof v === 'boolean'
const isNumber: Check = (v) => typeof v === 'number'
const nullOr = (check: Check): Rule => field((v) => v === null || check(v))
const oneOf = (options: readonly string[]): Check => (v) => typeof v === 'string' && options.includes(v)
const inRange = (min: number, max: number): Check => (v) => typeof v === 'number' && !(v < min || v > max)

function isGoalHistoryEntry(value: unknown): boolean {
  return isRecord(value)
    && isPositiveInt(value.days)
    && isPositiveInt(value.keystrokes)
    && typeof value.effectiveFrom === 'string'
    && Number.isFinite(Date.parse(value.effectiveFrom))
}

function isWindowSize(value: unknown): boolean {
  return isRecord(value) && typeof value.width === 'number' && typeof value.height === 'number'
}

/** A `viewMatrix` entry: physical `"row,col"` to a logical `{ row, col }`. */
function isViewMatrixEntry(key: string, cell: unknown): boolean {
  return isPosKey(key) && isRecord(cell) && isNonNegativeInt(cell.row) && isNonNegativeInt(cell.col)
}

const ANALYZE_RULES: Readonly<Record<keyof NonNullable<PipetteSettings['analyze']>, Rule>> = {
  fingerAssignments: map((key, finger) => isPosKey(key) && isFingerType(finger)),
  goalDays: nullOr(isPositiveInt),
  goalKeystrokes: nullOr(isPositiveInt),
  goalHistory: list(isGoalHistoryEntry),
  filters: ANALYZE_FILTER_RULES,
  compareFilters: ANALYZE_FILTER_RULES,
  showBenchmark: nullOr(isBoolean),
}

/** What the writers of `analyze` fill in for a value they did not get. A
 *  patch of a top-level field holds only what the user changed. */
const ANALYZE_DEFAULTS: Readonly<Record<string, unknown>> = {
  goalDays: DEFAULT_GOAL_DAYS,
  goalKeystrokes: DEFAULT_GOAL_KEYSTROKES,
  filters: DEFAULT_ANALYZE_FILTERS,
  compareFilters: DEFAULT_ANALYZE_FILTERS,
}

/** The rule of each field, in the order a file stores them. */
const SETTINGS_RULES: Readonly<Record<Exclude<keyof PipetteSettings, '_updatedAt'>, Rule>> = {
  _rev: field((v) => v === 1),
  keyboardLayout: field(isString),
  autoAdvance: field(isBoolean),
  layerPanelOpen: nullOr(isBoolean),
  basicViewType: nullOr(oneOf(['ansi', 'iso', 'jis', 'list', 'keyboard'])),
  splitKeyMode: nullOr(oneOf(['split', 'flat'])),
  quickSelect: nullOr(isBoolean),
  keymapScale: nullOr(inRange(0.3, 2.0)),
  keyEditorZoom: nullOr(inRange(50, 200)),
  layerNames: names(isString),
  typingTestResults: records(isValidTypingTestResult),
  typingTestConfig: TYPING_TEST_CONFIG_RULES,
  typingTestMonkeytypeConfig: TYPING_TEST_CONFIG_RULES,
  typingTestLanguage: nullOr(isString),
  typingTestViewOnly: nullOr(isBoolean),
  typingTestViewOnlyWindowSize: nullOr(isWindowSize),
  typingTestViewOnlyAlwaysOnTop: nullOr(isBoolean),
  typingTestViewOnlyOpacity: nullOr(isNumber),
  typingTestMemory: nullOr(isRecord),
  typingTestDisplayLines: nullOr(isNumber),
  typingTestFontSize: nullOr(isNumber),
  typingTestHideKeymap: nullOr(isBoolean),
  typingTestHideStatsRow: nullOr(isBoolean),
  typingTestHideControls: nullOr(isBoolean),
  typingTestSaveUnnamed: nullOr(isBoolean),
  typingTestComparisonBaselines: map((_key, baseline) => isTypingTestComparisonBaseline(baseline)),
  typingTestSettingsPanelOpen: nullOr(isBoolean),
  typingRecordEnabled: nullOr(isBoolean),
  typingSyncSpanDays: nullOr(isTypingSyncSpanDays),
  viewMode: nullOr(oneOf(VIEW_MODES)),
  analyze: section(ANALYZE_RULES),
  viewMatrix: map(isViewMatrixEntry),
  viewMatrixWires: nullOr(isBoolean),
  layerHoverPreview: nullOr(isBoolean),
  // Type only: the renderer clamps a value out of range
  // (`device-prefs-validate.ts`).
  layerHoverPreviewDelayMs: nullOr(isNumber),
  layerHoverAutoSwitch: nullOr(isBoolean),
  layerHoverAutoSwitchMs: nullOr(isNumber),
  entryHoverPreview: nullOr(isBoolean),
  keycodeTabOrder: list(isString),
}

const FIELD_NAMES = Object.keys(SETTINGS_RULES)

/** The object in a file's text, or null when the text is not a JSON object. */
export function parseSettingsObject(raw: string): StoredSettings | null {
  try {
    const parsed: unknown = JSON.parse(raw)
    return isRecord(parsed) ? parsed : null
  } catch {
    return null
  }
}

function readField(stored: StoredSettings, name: string): unknown {
  return readable(SETTINGS_RULES[name as keyof typeof SETTINGS_RULES], own(stored, name))
}

/** Whether a required field has no readable value, so that the app-wide
 *  defaults (`newSettingsBase`) have to give one. */
export function needsDefaults(stored: StoredSettings): boolean {
  return readField(stored, 'keyboardLayout') === undefined || readField(stored, 'autoAdvance') === undefined
}

/** The settings a read gives: the known fields that can be read, in this
 *  order; `_rev` is always 1 and a missing `layerNames` reads as `[]`. A field
 *  without a value is kept as an undefined property. */
export function normalizePipetteSettings(
  stored: StoredSettings,
  defaults: PipetteSettings = DEFAULT_PIPETTE_SETTINGS,
): PipetteSettings {
  const read = Object.fromEntries(FIELD_NAMES.map((name) => [name, readField(stored, name)])) as Partial<PipetteSettings>
  return {
    ...read,
    _rev: 1,
    keyboardLayout: read.keyboardLayout ?? defaults.keyboardLayout,
    autoAdvance: read.autoAdvance ?? defaults.autoAdvance,
    layerNames: read.layerNames ?? [],
  }
}

/** Whether a patch brings in only valid values. `null` removes a field, which
 *  the required ones do not allow. */
export function isValidPatch(patch: PipetteSettingsPatch): boolean {
  return Object.entries(patch).every(([name, value]) => {
    if (value === null) return name !== 'keyboardLayout' && name !== 'autoAdvance'
    const rule = own<Rule>(SETTINGS_RULES, name)
    return !rule || accepts(rule, value)
  })
}

/** Merge `patch` into `stored` one level deep, so the three analyze writers
 *  (filters / fingerAssignments / goal) only ever send their own sub-fields
 *  and never clobber each other's. `undefined` skips a sub-field (leave
 *  existing); an empty object/array clears that field's contents (e.g.
 *  fingerAssignments `{}` drops all overrides). */
function mergeAnalyze(stored: unknown, patch: Record<string, unknown>): Record<string, unknown> {
  const merged = new Map(isRecord(stored) ? Object.entries(stored) : [])
  for (const [name, value] of Object.entries(patch)) {
    if (value === undefined) continue
    const rule = own<Rule>(ANALYZE_RULES, name)
    merged.set(name, rule ? keepUnread(rule, merged.get(name), value, own(ANALYZE_DEFAULTS, name)) : value)
  }
  return Object.fromEntries(merged)
}

/** What stays of a field patched with null: the entries of a collection that
 *  cannot be read. The renderer sends null also when the last entry it shows
 *  is removed. */
function cleared(rule: Rule | undefined, stored: unknown): unknown {
  return rule?.kind === 'list' || rule?.kind === 'map' ? unread(rule, stored) : undefined
}

const AFTER_DAMAGE = '_afterDamage'

/** Whether `stored` was written in place of a damaged file and not merged
 *  yet. The marker does not count beside a time: a version that does not know
 *  it writes one and keeps the marker. */
export function isUnmerged(
  stored: StoredSettings,
): stored is StoredSettings & { _afterDamage: { fields: unknown[] } } {
  const marker = stored[AFTER_DAMAGE]
  return stored._updatedAt === undefined && isRecord(marker) && Array.isArray(marker.fields)
}

/** The fields a patch changes, a sub-field of `analyze` as `analyze.<name>`. */
function changedNames(patch: PipetteSettingsPatch): string[] {
  return Object.entries(patch).flatMap(([name, value]) => {
    if (value === undefined || name === '_rev') return []
    if (name !== 'analyze' || !isRecord(value)) return [name]
    return Object.entries(value).filter(([, v]) => v !== undefined).map(([sub]) => `analyze.${sub}`)
  })
}

/** What a write stores for `patch` applied to the stored object (null for a
 *  new file). Only the patch's defined keys change, so a writer never erases
 *  what another one owns; `null` removes a field, and `analyze` merges one
 *  level deeper. The file holds the result as `JSON.stringify` writes it. */
export function patchedSettings(
  stored: StoredSettings | null,
  patch: PipetteSettingsPatch,
  defaults: PipetteSettings = DEFAULT_PIPETTE_SETTINGS,
  damaged = false,
): StoredSettings {
  // A stored file is laid out with the known fields first, then the others in
  // their order. A new one holds the defaults, then what the patch adds.
  const merged = new Map<string, unknown>(stored
    ? [...FIELD_NAMES.map((name): [string, unknown] => [name, undefined]), ...Object.entries(stored)]
    : Object.entries(defaults))
  for (const [name, value] of Object.entries(patch)) {
    // `_rev` stays the file's: the renderer sends 1 along with every patch.
    if (value === undefined || name === '_rev') continue
    const rule = own<Rule>(SETTINGS_RULES, name)
    const before = merged.get(name)
    if (value === null) merged.set(name, cleared(rule, before))
    else if (name === 'analyze' && isRecord(value)) merged.set(name, mergeAnalyze(before, value))
    else merged.set(name, rule ? keepUnread(rule, before, value) : value)
  }
  const missing = { _rev: 1, keyboardLayout: defaults.keyboardLayout, autoAdvance: defaults.autoAdvance, layerNames: [] }
  for (const [name, value] of Object.entries(missing)) {
    if (merged.get(name) === undefined) merged.set(name, value)
  }
  // A file written in place of one that held no settings holds defaults apart
  // from what was changed since. It names those fields and the time of the
  // last change, and has no time of its own until the sync merge has put them
  // on Drive's settings (pipette-sync).
  const marker = damaged ? { fields: [] } : stored && isUnmerged(stored) ? stored._afterDamage : undefined
  const now = new Date().toISOString()
  merged.delete(AFTER_DAMAGE)
  merged.delete('_updatedAt')
  if (marker) {
    // An import has left its time in it (pipette-sync, local_data/import.rs).
    merged.set(AFTER_DAMAGE, { ...marker, fields: [...new Set([...marker.fields, ...changedNames(patch)])], at: now })
  }
  else merged.set('_updatedAt', now)
  return Object.fromEntries(merged)
}

/** What a new file starts from: the app-wide defaults the renderer shows
 *  for a keyboard without saved settings, so the first field-level save
 *  does not pin the shared constant's layout / auto-advance. */
export function newSettingsBase(
  config: Pick<AppConfig, 'defaultKeyboardLayout' | 'defaultAutoAdvance'>,
): PipetteSettings {
  return {
    ...DEFAULT_PIPETTE_SETTINGS,
    keyboardLayout: typeof config.defaultKeyboardLayout === 'string' && config.defaultKeyboardLayout.length > 0
      ? config.defaultKeyboardLayout
      : DEFAULT_PIPETTE_SETTINGS.keyboardLayout,
    autoAdvance: typeof config.defaultAutoAdvance === 'boolean'
      ? config.defaultAutoAdvance
      : DEFAULT_PIPETTE_SETTINGS.autoAdvance,
  }
}
