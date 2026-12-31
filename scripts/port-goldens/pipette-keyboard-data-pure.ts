// SPDX-License-Identifier: GPL-2.0-or-later
// The file rules that do not read a connected keyboard: checks of a file,
// favorites (made with the default keycode tables, as their worker does),
// CSV and names. pipette-keyboard-data.ts runs it.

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
  small: smallCases(),
  // A file of the vial-gui app, as the tests of the web app read it.
  bento: readFileSync(join(ROOT, 'src/renderer/hooks/__tests__/fixtures/bento-max.vil'), 'utf8'),
})
