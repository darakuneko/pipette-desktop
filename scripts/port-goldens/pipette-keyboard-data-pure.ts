// SPDX-License-Identifier: GPL-2.0-or-later
// The file rules that do not read a connected keyboard: checks of a file,
// favorites (made with the default keycode tables, as their worker does),
// settings files, CSV and names. pipette-keyboard-data.ts runs it.

import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import {
  buildCurrentFavoriteExport, buildFavoriteExport, favoriteDataForCurrent, favoriteImportData,
  planFavoriteImport, readFavoriteExportFile,
} from '../../src/shared/favorite-transfer'
import { runFavoriteTransfer } from '../../src/tauri-shim/workers/favorite-transfer-requests'
import {
  hasValidFavKeycodes, isFavoriteDataFile, isValidFavExportFile, isValidHubVialProtocol,
  isValidVialProtocol,
} from '../../src/shared/favorite-data'
import {
  isValidPrefs, mergeDefined, newSettingsBase, parsePipetteSettings, settingsToSave,
} from '../../src/shared/pipette-settings-normalize'
import { validateIpcPrefs } from '../../src/renderer/hooks/device-prefs-validate'
import {
  deriveLayerCount, hasValidKeycodes, isKeyboardDefinition, isVilFile, isVilFileV1, migrateVilFileToV2,
} from '../../src/shared/vil-file'
import { keycodesV5 } from '../../src/shared/keycodes/keycodes-v5'
import { keycodesV6 } from '../../src/shared/keycodes/keycodes-v6'
import { extractUidFromJson, uidBigIntToHex, uidHexToBigInt, stringifyWithBigIntUid } from '../../src/shared/vil-compat'
import { buildCsv } from '../../src/shared/csv-export'
import { generateKeymapC } from '../../src/shared/keymap-export'
import { qmkSettingsFieldKey } from '../../src/shared/qmk-settings-field-key'
import { resolveConnectedTappingTerm, resolveTappingTerm } from '../../src/shared/qmk-settings-tapping-term'
import { buildSnapshotFilename, snapshotFilenameForDisplay } from '../../src/shared/snapshot-filename'
import settingsDefs from '../../src/shared/qmk-settings-defs.json'
import type { FavoriteType } from '../../src/shared/types/favorite-store'
import type { PipetteSettingsPatch } from '../../src/shared/types/pipette-settings'
import type { VilFile } from '../../src/shared/types/protocol'
import { attempt, FIXED_NOW, fixClock, ROOT, write } from './pipette-keyboard-data-common'

fixClock()
console.warn = () => {}

const json = (v: unknown): string => JSON.stringify(v) ?? 'undefined'

// --- Keyboard files ---

function vilChecks(): unknown {
  const definition = { matrix: { rows: 2, cols: 3 }, layouts: { keymap: [['0,0']] } }
  const base: Record<string, unknown> = {
    version: 2, uid: '0x1', keymap: { '0,0,0': 4 }, encoderLayout: { '0,0,0': -1 }, macros: [0], layoutOptions: 0,
    tapDance: [], combo: [], keyOverride: [], altRepeatKey: [], qmkSettings: {}, definition,
  }
  const inputs: unknown[] = [null, 1, 'x', [], {}, base]
  for (const key of [...Object.keys(base), 'layerNames', 'macroJson']) {
    for (const value of [undefined, null, 0, 1, 2, 1.5, -1, '2', 'x', [], [1], ['a'], {}, true]) {
      inputs.push({ ...base, [key]: value })
    }
  }
  const definitions: unknown[] = [null, [], {}, definition, { ...definition, name: 1 }]
  for (const dynamic of [null, 1, [], {}, ...[null, 0, 1, 32, 33, 1.5, '4'].map((n) => ({ layer_count: n }))]) {
    definitions.push({ ...definition, dynamic_keymap: dynamic })
  }
  definitions.push(
    { matrix: { rows: '2', cols: 3 }, layouts: { keymap: [] } },
    { matrix: { rows: 2 }, layouts: { keymap: [] } },
    { matrix: [2, 3], layouts: { keymap: [] } },
    { matrix: { rows: 2, cols: 3 }, layouts: { keymap: {} } },
  )
  for (const d of definitions) inputs.push({ ...base, definition: d })
  for (const keycode of [0, 65535, 65536, 0x998ff, 0x99900, 0x99aff, 0x99b00, -1, 4.5, '4', null]) {
    inputs.push(
      { ...base, keymap: { '0,0,0': keycode } },
      { ...base, encoderLayout: { '0,0,0': keycode } },
      { ...base, tapDance: [{ onTap: keycode, onHold: 0, onDoubleTap: 0, onTapHold: 0, tappingTerm: -5 }] },
      { ...base, combo: [{ key1: 0, key2: 0, key3: 0, key4: 0, output: keycode }] },
      { ...base, keyOverride: [{ triggerKey: keycode, replacementKey: 0 }] },
      { ...base, altRepeatKey: [{ lastKey: 0, altKey: keycode }] },
    )
  }
  const keymaps: unknown[] = [
    {}, { '0,0,0': 1 }, { '3,0,0': 1, '1,0,0': 1 }, { 'x,0,0': 1 }, { ' 2abc,0,0': 1 }, { '-4,0,0': 1 },
    { '1e3,0,0': 1 }, { '07,1': 1 }, [1, 2, 3],
  ]
  return {
    files: inputs.map((input) => {
      const text = json(input)
      const parsed: unknown = text === 'undefined' ? undefined : JSON.parse(text)
      const ok = isVilFile(parsed)
      return {
        text,
        isVilFile: ok,
        ...(ok ? {
          v1: isVilFileV1(parsed as VilFile),
          validKeycodes: attempt(() => hasValidKeycodes(parsed as VilFile)),
        } : {}),
      }
    }),
    definitions: definitions.map((d) => ({ text: json(d), result: isKeyboardDefinition(d) })),
    layers: keymaps.map((keymap) => ({ keymap, count: deriveLayerCount(keymap as Record<string, number>) })),
    migrate: [
      { vil: { ...base, version: undefined, definition: undefined, extra: 1 }, context: { definition, viaProtocol: 9, vialProtocol: 6, featureFlags: 3 } },
      { vil: { ...base, version: 1 }, context: { definition } },
      { vil: { uid: '1', viaProtocol: 1, version: 1, macros: [] }, context: { definition, vialProtocol: 5 } },
    ].map(({ vil, context }) => ({
      vil: json(vil),
      context,
      result: JSON.stringify(migrateVilFileToV2(JSON.parse(json(vil)) as VilFile, context as never), null, 2),
    })),
    uids: ['0x0', '0x', '', ' ', '0', '10', '-0', '-5', '+7', '-0x1', '0X1f', '0o17', '0b11', '1.5', '1e3', 'nope',
      '0xFBF3B07838D7076A', '0x00ffee', '18446744073709551615', '123456789012345678901234567890', ' 12 ']
      .map((uid) => ({ uid, result: attempt(() => ({ decimal: uidHexToBigInt(uid).toString(), hex: uidBigIntToHex(uidHexToBigInt(uid)) })) })),
    extract: ['{}', '{"uid": 18147293849398344426}', '{"uid":"5","a":{"uid" \n :\t7}}', '{"uid":-4}', '{"uid":0012}',
      '{"a":"\\"uid\\": 3","uid":4}', '"uid":1.5', '{"uid":123456789012345678901234567890}']
      .map((raw) => ({ raw, result: extractUidFromJson(raw) })),
    stringified: [
      { obj: { version: 1, uid: 'x', a: [1] }, uid: '18147293849398344554' },
      { obj: { b: 1 }, uid: '0' },
    ].map(({ obj, uid }) => ({ obj, uid, result: stringifyWithBigIntUid(obj, BigInt(uid)) })),
  }
}

// --- Favorites ---

const TYPES: FavoriteType[] = ['tapDance', 'macro', 'combo', 'keyOverride', 'altRepeatKey']

function favoriteCases(): unknown {
  const td = (a: number): unknown => ({ onTap: a, onHold: 0xe0, onDoubleTap: 0x5221, onTapHold: 0x7700, tappingTerm: 200 })
  const stored: Record<FavoriteType, unknown[]> = {
    tapDance: [
      td(4), td(0x7c00), td(0x4104), td(0x999c3), td(65535), { onTap: 'KC_A' },
      // The NKRO and EE_HANDS keys of protocols 6 and 5.
      td(0x7011), td(0x701f), td(0x5c09), td(0x5d02),
    ],
    macro: [[['text', 'Hello ✓'], ['tap', 'KC_A', 'M1'], ['down', 'KC_LSFT'], ['up', 'KC_LSFT'], ['delay', 100]], [], [[1]]],
    combo: [{ key1: 4, key2: 5, key3: 0, key4: 0, output: 0x0204 }],
    keyOverride: [{ triggerKey: 0x2a, replacementKey: 0x7820, layers: 65535, triggerMods: 2, negativeMods: 0, suppressedMods: 2, options: 7, enabled: true }],
    altRepeatKey: [{ lastKey: 6, altKey: 0x7e00, allowedMods: 0, options: 0, enabled: true }],
  }
  const exports = []
  const files: string[] = []
  for (const scope of TYPES) {
    const bodies: { label?: unknown; savedAt?: unknown; body: string }[] = stored[scope].map((data, i) => ({
      label: `${scope} ${i} ✓`, savedAt: `2026-01-0${i + 1}T00:00:00.000Z`, body: JSON.stringify({ type: scope, data }),
    }))
    bodies.push(
      { label: 'bad', savedAt: 's', body: 'not json' }, { label: 'none', savedAt: 's', body: '{"type":"x"}' },
      { label: 'null', savedAt: 's', body: '{"data":null}' }, { label: 'top null', savedAt: 's', body: 'null' },
      { body: JSON.stringify({ data: stored[scope][0] }) }, { label: 5, savedAt: null, body: '{"data":5}' },
    )
    for (const vialProtocol of [5, 6, -1, 9]) {
      const built = buildFavoriteExport(scope, vialProtocol, bodies, false, new Date())
      if ('content' in built && vialProtocol > 0 && vialProtocol < 7) files.push(built.content)
      exports.push({
        scope, vialProtocol, bodies, built,
        single: [bodies[0], bodies[bodies.length - 1], { label: 'bad', savedAt: 's', body: 'x' }]
          .map((body) => buildFavoriteExport(scope, vialProtocol, [body], true, new Date())),
        empty: buildFavoriteExport(scope, vialProtocol, [], false, new Date()),
        hub: runFavoriteTransfer({ op: 'hubExport', scope, vialProtocol, entry: bodies[0] }),
        current: [
          JSON.stringify({ type: scope, data: stored[scope][0] }), '{"data":null}', '{}', 'x', 'null',
        ].map((dataJson) => ({
          dataJson,
          result: attempt(() => buildCurrentFavoriteExport(scope, vialProtocol, dataJson, new Date())),
        })),
      })
    }
  }
  const good = JSON.parse(files[0]) as Record<string, unknown>
  const entry = { label: 'a', savedAt: 's', data: { onTap: 'KC_A', onHold: 'PDF(1)', onDoubleTap: 'RGB_TOG', onTapHold: 'M1', tappingTerm: 1 } }
  const file = (categories: unknown, more: Record<string, unknown> = {}): string =>
    json({ app: 'pipette', version: 3, scope: 'fav', exportedAt: 'x', vial_protocol: 6, categories, ...more })
  const raws = [
    ...files,
    ...files.map((f) => f.replace('"vial_protocol": 5', '"vial_protocol": 6')),
    ...files.map((f) => f.replace(/\n {2}"vial_protocol": \d,/, '').replace('"version": 3', '"version": 2')),
    file({ td: [entry, { ...entry, data: null }, { ...entry, data: { ...entry.data, onTap: 70000 } }] }),
    file({ td: [entry] }, { vial_protocol: 5 }), file({ td: [entry] }, { vial_protocol: undefined }),
    // The hex text of keys that older builds had no name for.
    file({ td: [{ ...entry, data: { ...entry.data, onTap: '0x7011', onHold: '0x701f' } }] }),
    file({ td: [{ ...entry, data: { ...entry.data, onTap: '0x5c09', onHold: '0x5d02' } }] }, { vial_protocol: 5 }),
    file({ td: [], macro: [{ label: '\ud800', savedAt: 's', data: [['tap', 'NOPE']] }] }),
    file({ constructor: [] }), file({ td: [entry], toString: [], combo: [] }), file({ nope: [] }),
    file({ td: [{ label: 'a', data: 1 }] }), file({ td: [{ savedAt: 'a', data: 1 }] }),
    file({ td: [{ label: 'a', savedAt: 's' }] }), file({ td: {} }), file([]), file({}),
    file({}, { version: 4 }), file({}, { app: 'other' }), file({}, { scope: 'x' }), file({}, { exportedAt: 1 }),
    file({}, { vial_protocol: '6' }), file({}, { vial_protocol: null }), 'null', '[]', '1', 'x',
    json({ ...good, extra: 1 }),
  ]
  // Names the TypeScript reads as KC_NO because no keyboard is connected,
  // though the protocol has them. The crate keeps their numbers, so for a file
  // with one its result is recorded from the file with the numbers spelled out.
  const spelled = (raw: string): string => {
    const version = /"vial_protocol": ?5\b/.test(raw) ? keycodesV5 : keycodesV6
    return ['PDF(1)', 'M1'].reduce(
      (text, name) => text.replaceAll(`"${name}"`, `"0x${version.kc[name].toString(16)}"`), raw,
    )
  }
  return {
    exports,
    imports: raws.map((raw) => ({
      raw,
      ...(raw.includes('"data":{') || raw.includes('"data": {') ? { spelled: importResult(spelled(raw)) } : {}),
      result: importResult(raw),
    })),
    data: TYPES.flatMap((type) => [...stored[type], null, 5, {}, []].map((data) => ({
      type, data,
      isFile: isFavoriteDataFile({ type, data }, type),
      wrongType: isFavoriteDataFile({ type: 'x', data }, type),
      validKeycodes: hasValidFavKeycodes(type, data),
      imported: favoriteImportData(type, 6, data),
    }))),
    protocols: [0, 6, -1, 1.5, '6', null].map((v) => ({ value: v, local: isValidVialProtocol(v), hub: isValidHubVialProtocol(v) })),
    now: FIXED_NOW,
  }
}

function importResult(raw: string): unknown {
  return attempt(() => {
    const read = readFavoriteExportFile(raw)
    if (!read) return null
    return {
      valid: isValidFavExportFile(read),
      current: Object.fromEntries(TYPES.map((scope) => [scope, attempt(() => favoriteDataForCurrent(scope, read))])),
      plan: planFavoriteImport(read),
    }
  })
}

// --- Settings ---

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
      { date: 1, wpm: 1, accuracy: 2 }, null, 5,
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

/** Whether the TypeScript accepts a file that has `fields` beside the two it
 *  must have. */
const accepts = (fields: Record<string, unknown>): boolean =>
  isValidPrefs({ keyboardLayout: 'q', autoAdvance: true, ...fields })

const isObject = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !Array.isArray(value)

/** The properties whose value the TypeScript judges property by property. */
const SECTIONS = /^analyze(\.(filters|compareFilters)(\.(heatmap|wpm|interval|activity(\.calendar)?|layer|ergonomics|bigrams|layoutComparison))?)?$/

/** The collections judged entry by entry. */
const MAPS = ['analyze.fingerAssignments', 'viewMatrix', 'typingTestComparisonBaselines']
const LISTS = ['analyze.goalHistory', 'keycodeTabOrder']

/** What can be read of `object` at `path`: what `isValidPrefs` accepts when it
 *  is there alone, and of a section or a collection it refuses, the same for
 *  its properties or entries. A layer name that is no text reads as an empty
 *  one. */
function readable(object: Record<string, unknown>, path: string[] = []): Record<string, unknown> {
  const out: Record<string, unknown> = {}
  for (const [key, value] of Object.entries(object)) {
    const here = [...path, key]
    const dotted = here.join('.')
    const reads = (it: unknown): boolean =>
      accepts(here.reduceRight<unknown>((inner, part) => ({ [part]: inner }), it) as Record<string, unknown>)
    if (reads(value)) out[key] = value
    else if (SECTIONS.test(dotted) && isObject(value)) out[key] = readable(value, here)
    else if (MAPS.includes(dotted) && isObject(value)) {
      out[key] = Object.fromEntries(Object.entries(value).filter(([k, v]) => reads({ [k]: v })))
    } else if (LISTS.includes(dotted) && Array.isArray(value)) out[key] = value.filter((item) => reads([item]))
    else if (dotted === 'layerNames' && Array.isArray(value)) {
      out[key] = value.map((name) => typeof name === 'string' ? name : '')
    }
  }
  return out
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

function settingsCases(): unknown {
  const defaults = ['qwerty-default', false, false, 'jis', 'flat', true] as const
  const inputs = settingsInputs()
  const patches: unknown[] = [
    {}, { keymapScale: 2 }, { typingTestMemory: null, viewMatrix: null }, { analyze: { goalDays: 3 } },
    { analyze: {} }, { analyze: null }, { analyze: 5 }, { layerNames: ['z'] }, { newField: 1, quickSelect: false },
    { _rev: 1, keyboardLayout: 'x', autoAdvance: false },
  ]
  const bases = [inputs[5], inputs[6], { keyboardLayout: 'q', autoAdvance: false }]
  // The crate reads any object, field by field; what the TypeScript makes of
  // the readable fields is what it must come to.
  const prefsOf = (data: unknown): unknown => validateIpcPrefs(
    data as never, ...(defaults as never as Parameters<typeof validateIpcPrefs> extends [unknown, ...infer R] ? R : never))
  const inputCase = (input: unknown): Record<string, unknown> => {
    const text = JSON.stringify(input)
    const settings = parsePipetteSettings(text)
    const data: unknown = JSON.parse(text)
    const read = isObject(data) ? readable(data) : null
    return {
      text,
      normalized: settings && JSON.stringify(settings),
      saved: settings && JSON.stringify(settingsToSave(settings)),
      readable: read && JSON.stringify(read),
      prefs: read && prefsOf({ keyboardLayout: defaults[0], autoAdvance: defaults[1], ...read }),
    }
  }
  return {
    defaults,
    inputs: inputs.map(inputCase),
    odd: inputCase(oddSettings()),
    merges: bases.flatMap((b) => patches.map((patch) => {
      const base = JSON.stringify(b)
      const merged = mergeDefined(parsePipetteSettings(base)!, patch as PipetteSettingsPatch)
      return { base, patch, result: JSON.stringify(settingsToSave(merged)) }
    })),
    newBases: [
      { defaultKeyboardLayout: 'jis', defaultAutoAdvance: false }, { defaultKeyboardLayout: '', defaultAutoAdvance: true },
      {}, { defaultKeyboardLayout: 5 },
    ].map((config) => {
      const fresh = newSettingsBase(config as never)
      return {
        config,
        result: JSON.stringify(settingsToSave(mergeDefined(fresh, { keymapScale: 1.5, autoAdvance: undefined }))),
      }
    }),
    now: FIXED_NOW,
  }
}

// --- Small formats ---

function smallCases(): unknown {
  const fields = ['plain', '', null, 0, -1, 1.5, 1e21, true, '=1+1', '  =x', '\t\r\n +a', '-', '@x', 'a,b', 'say "hi"', 'two\nlines', 'cr\rend', ' lead', [1, 2], { a: 1 }]
  const rows = [fields.slice(0, 4), fields, []]
  const keymap = new Map([['0,0,0', 4], ['0,0,1', 0x5221], ['1,0,0', 0x999c3]])
  const encoder = new Map([['0,0,0', 0x80], ['0,0,1', 0x81]])
  const serialize = (n: number): string => `K${n}`
  const keymapInputs = [
    { layers: 2, matrixRows: 1, matrixCols: 2, encoderCount: 2, customKeycodes: [{ name: 'A', title: 't', shortName: 's' }, { title: 'x' }, { name: '' }, { name: 5 }] },
    { layers: 0, matrixRows: 1, matrixCols: 1, encoderCount: 1, customKeycodes: [] },
    { layers: 1, matrixRows: 0, matrixCols: 1, encoderCount: 0 },
    { layers: 1, matrixRows: 1.5, matrixCols: 1, encoderCount: 0 },
    { layers: 1, matrixRows: 2, matrixCols: -1, encoderCount: 0 },
    { layers: 1.5, matrixRows: 2, matrixCols: 1, encoderCount: 0 },
    { layers: 1, matrixRows: 1, matrixCols: 1, encoderCount: 0, customKeycodes: [null] },
  ]
  const tabs = settingsDefs.tabs as { name: string; fields: { qsid: number; bit?: number; title: string }[] }[]
  return {
    csv: { headers: ['a', 'b,c', '=d'], rows, result: buildCsv(['a', 'b,c', '=d'], rows), empty: buildCsv([], []) },
    keymapC: {
      keymap: Object.fromEntries(keymap),
      encoderLayout: Object.fromEntries(encoder),
      cases: keymapInputs.map((input) => ({
        input,
        result: attempt(() => generateKeymapC({ ...input, keymap, encoderLayout: encoder, serializeKeycode: serialize } as never)),
      })),
    },
    fieldKeys: tabs.map((t) => ({ name: t.name, fields: t.fields.map((f) => ({ title: f.title, key: qmkSettingsFieldKey(f) })) })),
    tappingTerm: [undefined, {}, { 7: [] }, { 7: [200] }, { 7: [200, 0] }, { 7: [0, 0] }, { 7: [44, 1, 9] }, { 7: [256, 256] }, { 8: [1, 1] }]
      .map((values) => ({ values: values ?? null, result: resolveTappingTerm(values as never) })),
    connected: [[true, false, '0x1'], [false, false, '0x1'], [true, true, '0x1'], [true, false, '0x0'], [true, false, ''], [true, false, undefined]]
      .map(([connected, file, uid]) => ({
        connected, file, uid: uid ?? null,
        result: resolveConnectedTappingTerm(connected as boolean, file as boolean, uid as string | undefined, { termMs: 150, reported: true }),
      })),
    filenames: [['KB', 'id1'], ['a'.repeat(118) + '😀😀', 'id2'], ['_'.repeat(121), 'id3'], ['鍵'.repeat(41), ''], ['name_.pipette', 'p']]
      .map(([device, id]) => {
        const filename = buildSnapshotFilename(device, '2026-03-15T14-35-29.037Z', id)
        return {
          device, id, filename,
          display: [filename, `${device}.pipette`, filename.replace('.pipette', '.json')].map((f) => snapshotFilenameForDisplay(f, id)),
        }
      }),
  }
}

write('pure.json', {
  vil: vilChecks(),
  favorites: favoriteCases(),
  settings: settingsCases(),
  small: smallCases(),
  // A file of the vial-gui app, as the tests of the web app read it.
  bento: readFileSync(join(ROOT, 'src/renderer/hooks/__tests__/fixtures/bento-max.vil'), 'utf8'),
})
