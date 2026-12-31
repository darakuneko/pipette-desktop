// SPDX-License-Identifier: GPL-2.0-or-later
// Whole keyboard files made and opened by the TypeScript with one keyboard
// connected, and the macro and file conversions that read its keycode tables.
// Usage: pipette-keyboard-data.ts runs it as `make <protocol>` and then
// `open <protocol>`.
//
// The keyboard is that of pipette-keyboard-data-keyboard.ts. Only the Tauri
// `invoke` under the HID transport is replaced.

import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import * as protocol from '../../src/tauri-shim/protocol'
import { createProtocolMembers } from '../../src/tauri-shim/protocol-members'
import { emptyState, type KeyboardState } from '../../src/renderer/hooks/keyboard-types'
import { useKeyboardPersistence } from '../../src/renderer/hooks/useKeyboardPersistence'
import { useKeyboardLoaders } from '../../src/renderer/hooks/useKeyboardLoaders'
import { useFileIO } from '../../src/renderer/hooks/useFileIO'
import { keyboardMacros } from '../../src/renderer/hooks/keyboard-macros'
import { buildKeymapC } from '../../src/renderer/hooks/keymap-file-builders'
import {
  buildSnapshotExportParams, buildVilExportContext,
} from '../../src/renderer/export/snapshot-export-params'
import { serializeForCExport } from '../../src/shared/keycodes/keycodes'
import { isKnownVialProtocol } from '../../src/shared/keycodes/convert-keycode'
import { generateKeymapC } from '../../src/shared/keymap-export'
import { deserializeMacro, macroActionsToJson, splitMacroBuffer } from '../../src/shared/macro'
import { isVialGuiFile, vilToVialGuiJson } from '../../src/shared/vil-compat'
import { withoutInvalidMacroText } from '../../src/shared/vial-gui-dialect'
import { deriveLayerCount, isVilFile, isVilFileV1 } from '../../src/shared/vil-file'
import { withKeycodesOf } from '../../src/shared/vil-protocol'
import type { KeyboardDefinition, VilFile } from '../../src/shared/types/protocol'
import { attempt, FIXTURES, renderHook, ROOT, write } from './pipette-keyboard-data-common'
import { conversionCases, entryCases, macroCases, vialGuiCases } from './pipette-keyboard-data-cases'
import {
  connect, connectForSnapshot, encoderState, ENCODER_DEFINITION, fullState, parsedState, PROTOCOL, richState,
  snapshotMacroCount, virtualState,
} from './pipette-keyboard-data-keyboard'

const phase = process.argv[2]

// --- HID ---

let packets: string[] = []
/** Packets still answered before one fails; negative for never. */
let failAfter = -1

async function invoke(command: string, args: { data: number[] }): Promise<number[]> {
  if (command !== 'send_receive') throw new Error(`unexpected command ${command}`)
  if (failAfter === 0) {
    failAfter = -1
    throw 'gone'
  }
  if (failAfter > 0) failAfter--
  // Without the trailing zeros.
  packets.push(Buffer.from(args.data).toString('hex').replace(/(00)+$/, ''))
  return new Array<number>(32).fill(0)
}

const globals = globalThis as unknown as { window: Record<string, unknown> }
globals.window = { __TAURI_INTERNALS__: { invoke }, confirm: () => true }
console.error = () => {}
console.warn = () => {}

interface Call {
  method: string
  args: unknown[]
  packets: string[]
  failed?: true
}

let calls: Call[] = []

const members = createProtocolMembers(protocol, async () => null) as unknown as Record<string, (...args: unknown[]) => Promise<unknown>>
const recordingApi = Object.fromEntries(Object.entries(members).map(([method, run]) => [
  method,
  async (...args: unknown[]) => {
    const from = packets.length
    const call: Call = { method, args: JSON.parse(JSON.stringify(args)) as unknown[], packets: [] }
    calls.push(call)
    try {
      return await run(...args)
    } catch (err) {
      call.failed = true
      throw err
    } finally {
      call.packets = packets.slice(from)
    }
  },
]))

// --- State and hooks ---

function stateJson(s: KeyboardState): unknown {
  return {
    isDummy: s.isDummy,
    viaProtocol: s.viaProtocol,
    vialProtocol: s.vialProtocol,
    uid: s.uid,
    definition: s.definition,
    layers: s.layers,
    rows: s.rows,
    cols: s.cols,
    keymap: Object.fromEntries(s.keymap),
    encoderLayout: Object.fromEntries(s.encoderLayout),
    encoderCount: s.encoderCount,
    layoutOptions: s.layoutOptions,
    macroCount: s.macroCount,
    macroBufferSize: s.macroBufferSize,
    macroBuffer: s.macroBuffer,
    parsedMacros: s.parsedMacros,
    tapDanceEntries: s.tapDanceEntries,
    comboEntries: s.comboEntries,
    keyOverrideEntries: s.keyOverrideEntries,
    altRepeatKeyEntries: s.altRepeatKeyEntries,
    featureFlags: s.dynamicCounts.featureFlags,
    supportedQsids: [...s.supportedQsids],
    qmkSettingsValues: s.qmkSettingsValues,
    layerNames: s.layerNames,
    unlocked: s.unlockStatus.unlocked,
  }
}

function persistence(state: KeyboardState) {
  const holder = { current: state }
  let needsUnlock = false
  const hook = renderHook(() => useKeyboardPersistence(
    (update) => {
      holder.current = typeof update === 'function' ? update(holder.current) : update
    },
    { stateRef: holder, qmkSettingsBaselineRef: { current: {} }, saveLayerNamesRef: { current: () => {} } } as never,
    () => {},
    { current: { onUnlock: () => { needsUnlock = true } } },
    async () => {},
  ))
  return { ...hook, holder, needsUnlock: () => needsUnlock }
}

// --- Make ---

function filesOf(name: string, state: KeyboardState): unknown {
  // The keyboard of the state, which is also the one its snapshot describes.
  connect(state.layers)
  const { serialize, serializeVialGui } = persistence(state)
  const pipette = JSON.stringify(serialize(), null, 2)
  const vil = JSON.parse(pipette) as VilFile
  const protocols = { macroCount: snapshotMacroCount(vil), vialProtocol: PROTOCOL, viaProtocol: 9 }
  const live = { pipette, vil: serializeVialGui(), keymapC: buildKeymapC(state) }
  return {
    name,
    state: stateJson(state),
    macros: keyboardMacros(state) ?? null,
    ...live,
    ...snapshotExports(vil, null, protocols),
  }
}

/** The `.vil` file and the keymap.c of a snapshot. */
function snapshotExports(
  vil: VilFile,
  fallbackDefinition: KeyboardDefinition | null,
  protocols: { macroCount: number; vialProtocol: number; viaProtocol: number },
): { snapshotVil: string; snapshotKeymapC: string } {
  const params = () => buildSnapshotExportParams(vil, { fallbackDefinition, ...protocols })
  connectForSnapshot(vil, fallbackDefinition, deriveLayerCount(vil.keymap))
  const snapshotVil = withKeycodesOf(vil, () => vilToVialGuiJson(vil, buildVilExportContext(vil, params(), protocols)))
  connectForSnapshot(vil, fallbackDefinition, 32)
  const snapshotKeymapC = withKeycodesOf(vil, () => generateKeymapC({ ...params(), serializeKeycode: serializeForCExport }))
  return { snapshotVil, snapshotKeymapC }
}

/** `applyDefinition` on the virtual keyboard. */
function definitionCases(): unknown {
  connect()
  const definitions = [
    ENCODER_DEFINITION,
    { matrix: { rows: 1, cols: 2 }, layouts: {} },
  ] as KeyboardDefinition[]
  return definitions.map((definition) => {
    const hook = persistence({ ...virtualState(), encoderCount: 7 })
    hook.applyDefinition(definition)
    return { definition, state: stateJson(hook.holder.current) }
  })
}

/** Files that name keys by the hex text that older builds wrote for keys
 *  without a name of their own: each opens as the same key and is written back
 *  by name. */
async function oldHexCases(): Promise<unknown> {
  const names = PROTOCOL === 6
    ? ['0x7011', '0x7012', '0x7013', '0x701e', '0x701f']
    : ['0x5c09', '0x5c12', '0x5c14', '0x5d01', '0x5d02']
  const [a, b, c, d, e] = names
  const raw = JSON.stringify({
    version: 1,
    uid: 1,
    layout: [[[...names, 'KC_A']]],
    encoder_layout: [[[a, b]]],
    tap_dance: [[a, b, c, d, 200]],
    combo: [[a, b, c, d, e]],
    macro: [[['tap', ...names]]],
    vial_protocol: PROTOCOL,
  })
  connect()
  const vil = (await load(raw))!
  const context = {
    rows: 1, cols: 6, layers: 1, encoderCount: 1, vialProtocol: PROTOCOL, viaProtocol: 9,
    macroActions: splitMacroBuffer(vil.macros, 1).map(
      (m) => JSON.parse(macroActionsToJson(deserializeMacro(m, PROTOCOL))) as unknown[],
    ),
  }
  const written = {
    loaded: JSON.stringify(vil),
    context,
    vil: vilToVialGuiJson(vil, context),
    keymapC: generateKeymapC({
      layers: 1,
      matrixRows: 1,
      matrixCols: 6,
      keymap: new Map(Object.entries(vil.keymap)),
      encoderLayout: new Map(Object.entries(vil.encoderLayout)),
      encoderCount: 1,
      serializeKeycode: serializeForCExport,
    }),
  }
  // A `.pipette` file whose named macros hold the hex text.
  const snapshot = JSON.stringify({ ...vil, version: 2, definition: virtualState().definition, vialProtocol: PROTOCOL })
  return { raw, ...written, snapshot, opened: openFile(snapshot) }
}

// --- Open ---

// What many cases record alike is written once, and named by its place.
const pool: unknown[] = []
const places = new Map<string, number>()

function pooled(value: unknown): number {
  const text = JSON.stringify(value) ?? 'null'
  let place = places.get(text)
  if (place === undefined) {
    place = pool.push(value) - 1
    places.set(text, place)
  }
  return place
}

function pooledState(state: KeyboardState): Record<string, number> {
  return Object.fromEntries(
    Object.entries(stateJson(state) as Record<string, unknown>).map(([k, v]) => [k, pooled(v)]),
  )
}

interface Made {
  states: { name: string; pipette: string; vil: string }[]
}

/** A vial-gui file of a `vialProtocol` keyboard that names keys by their
 *  numbers: MO(1), a macro key, a plain key and a fourth one, which for
 *  protocol 6 is QK_REPEAT_KEY, a key protocol 5 lacks. */
function hexFiles(vialProtocol: number, name: string): Record<string, unknown> {
  const [layerKey, macroKey, plain, onlyHere] = vialProtocol === 6
    ? ['0x5221', '0x7700', '0x4', '0x7c79']
    : ['0x5101', '0x5f12', '0x04', '0x5c02']
  return {
    [name]: {
      version: 1, uid: 1, vial_protocol: vialProtocol, via_protocol: 9,
      layout: [[[layerKey, macroKey, plain, onlyHere, 'KC_B', -1]]],
      encoder_layout: [[[layerKey, onlyHere]]],
      tap_dance: [[layerKey, plain, macroKey, 'KC_A', 200], [onlyHere, plain, plain, plain, 150]],
      combo: [[plain, layerKey, 'KC_NO', 'KC_NO', macroKey]],
      key_override: [{ trigger: layerKey, replacement: plain, layers: 1, trigger_mods: 0, negative_mod_mask: 0, suppressed_mods: 0, options: 128 }],
      alt_repeat_key: [{ keycode: plain, alt_keycode: layerKey, allowed_mods: 0, options: 8 }],
      macro: [[['tap', layerKey, plain], ['text', 'x']], [['down', onlyHere]], [['up', macroKey]]],
    },
  }
}

/** A file of an older build, or a broken one. */
function otherFiles(): { name: string; text: string }[] {
  const state = virtualState()
  connect()
  const good = persistence(state).serialize()
  const small: VilFile = {
    uid: '0x1234567890ABCDEF', keymap: { '0,0,0': 4, '1,0,1': 5 }, encoderLayout: {}, macros: [], layoutOptions: 0,
    tapDance: [], combo: [], keyOverride: [], altRepeatKey: [], qmkSettings: {},
  }
  const definition = { name: 'Test KB', matrix: { rows: 2, cols: 3 }, layouts: { keymap: [['0,0', '0,1', '0,2'], ['1,0', '1,1', '1,2']] } }
  const v2 = { version: 2, ...small, definition }
  const files: Record<string, unknown> = {
    v1: small,
    v1ExplicitWithDefinition: { version: 1, ...small, definition },
    v2Minimal: v2,
    v2Full: { ...v2, layerNames: ['Base'], qmkSettings: { 1: [100], 2: [200] }, macros: [65, 0, 1, 1, 4, 0], extra: 1 },
    v2MacroJson: { ...v2, macros: [1, 1, 4, 1, 1, 0, 0, 67, 0], macroJson: [[['tap', 'KC_A', 'KC_NO']], [['text', 'C']]], vialProtocol: 6 },
    v2Names: { ...v2, macros: [], macroJson: [[['tap', 'M0', 'USER00', 'TD(0)']]], tapDance: good.tapDance.slice(0, 2), featureFlags: 3 },
    future: { ...v2, version: 3 },
    layers33: { ...v2, keymap: { '32,0,0': 4 } },
    layersOdd: { ...v2, keymap: { 'x,0,0': 4, ' 2abc,0,0': 5 } },
    qmkNotArray: { ...v2, qmkSettings: { 1: 5 } },
    entryNull: { ...v2, combo: [null] },
    entryEmpty: { ...v2, tapDance: [{}] },
    keycodeString: { ...v2, keymap: { '0,0,0': 'KC_A' } },
    keycodeLarge: { ...v2, keymap: { '0,0,0': 65536 } },
    keycodeFraction: { ...v2, keymap: { '0,0,0': 4.5 } },
    keycodeMinusOne: { ...v2, keymap: { '0,0,0': -1 } },
    encoderMinusOne: { ...v2, encoderLayout: { '0,0,0': -1, '0,0,1': 4 } },
    v5StandIns: {
      ...v2, vialProtocol: 5, keymap: { '0,0,0': 0x999c3, '0,0,1': 4 }, encoderLayout: { '0,0,0': 0x99900, '0,0,1': 4 },
      tapDance: [{ onTap: 0x999c3, onHold: 4, onDoubleTap: 0, onTapHold: 0, tappingTerm: 200 }, good.tapDance[0]],
    },
    definitionBad: { ...v2, definition: { matrix: { rows: 2 } } },
    definitionMissing: { version: 2, ...small },
    versionZero: { ...v2, version: 0 },
    versionText: { ...v2, version: '2' },
    noUid: { ...v2, uid: undefined },
    uidNumber: { ...v2, uid: 5 },
    macrosObject: { ...v2, macros: {} },
    layerNamesNumber: { ...v2, layerNames: [1] },
    macroJsonText: { ...v2, macroJson: 'x' },
    keymapNull: { ...v2, keymap: null },
    keymapArray: { ...v2, keymap: [4, 5] },
    layoutOptionsMissing: { ...v2, layoutOptions: undefined },
  }
  const vialGui: Record<string, unknown> = {
    guiPlain: { version: 1, uid: 1, layout: [[['KC_A', 'KC_B']]], macro: [[['text', 'hi'], ['tap', 'KC_A']], [['bad']]] },
    guiWideMacro: { version: 1, uid: 1, layout: [], macro: [[['tap', 'LSFT(KC_A)']]], vial_protocol: 1 },
    guiMacroText: { version: 1, uid: 1, layout: [], macro: 'ab' },
    guiMacroNumber: { version: 1, uid: 1, layout: [], macro: 5 },
    guiLayoutNull: { version: 1, uid: 1, layout: [null] },
    guiBadKeycode: { version: 1, uid: 1, layout: [[[70000]]] },
    guiShortTapDance: { version: 1, uid: 1, layout: [], tap_dance: [['KC_A']] },
    guiNoVersion: { uid: 1, layout: [] },
    ...hexFiles(PROTOCOL === 6 ? 5 : 6, 'guiHexOther'),
    ...hexFiles(PROTOCOL, 'guiHexSame'),
    guiMacroTyped: {
      version: 1, uid: 1, layout: [], vial_protocol: PROTOCOL,
      macro: [[['text', 'é!'], ['tap', 'KC_A']], [['text', 'あ😀']], [['text', 'ok']], [['text', 'a\tb'], ['delay', 5], ['text', '']]],
    },
    guiSettingValues: {
      version: 1, uid: 1, layout: [],
      settings: { 1: -1, 2: 1.5, 5: 'x', 6: 300, 7: 150, 9: 70000, 21: -2147483648 },
    },
  }
  const gpk = readFileSync(join(ROOT, 'src/renderer/hooks/__tests__/fixtures/bento-max.vil'), 'utf8')
  const pretty = JSON.stringify(good, null, 2)
  return [
    // Snapshots exist that hold only as many bytes as a number needs.
    { name: 'v2ShortSettings', text: JSON.stringify({ ...v2, qmkSettings: { 7: [150], 2: [200, 0], 21: [1], 99: [3] } }) },
    ...Object.entries({ ...files, ...vialGui }).map(([name, v]) => ({ name, text: JSON.stringify(v) })),
    { name: 'bento', text: gpk },
    { name: 'empty', text: '' },
    { name: 'null', text: 'null' },
    { name: 'array', text: '[]' },
    { name: 'truncated', text: pretty.slice(0, pretty.length / 2) },
    { name: 'bom', text: `\ufeff${pretty}` },
    { name: 'trailing', text: `${pretty}x` },
  ]
}

/** The macros the import of a vial-gui file asks about: those with text a
 *  macro cannot type. */
function askedMacros(text: string): number[] | undefined {
  try {
    const data = JSON.parse(text) as Record<string, unknown>
    if (isVilFile(data) || !isVialGuiFile(data)) return undefined
    return withoutInvalidMacroText((data.macro as unknown[][]) ?? []).changed
  } catch {
    return undefined
  }
}

async function load(text: string): Promise<VilFile | null> {
  let applied: VilFile | null = null
  globals.window.vialAPI = { loadLayout: async () => ({ success: true, data: text }) }
  const { loadLayout } = renderHook(() => useFileIO({
    deviceUid: '0x0',
    deviceName: 'kb',
    vialProtocol: PROTOCOL,
    serialize: () => ({}) as VilFile,
    applyVilFile: async (vil) => {
      applied = vil
      return { ok: true }
    },
  }))
  await loadLayout()
  return applied
}

async function apply(vil: VilFile, state: KeyboardState, fail = -1): Promise<unknown> {
  connect()
  globals.window.vialAPI = recordingApi
  calls = []
  packets = []
  failAfter = fail
  const hook = persistence(state)
  const result = await attemptAsync(() => hook.applyVilFile(vil))
  failAfter = -1
  return {
    result,
    calls: calls.map(pooled),
    needsUnlock: hook.needsUnlock(),
    state: pooledState(hook.holder.current),
  }
}

async function attemptAsync<T>(run: () => Promise<T>): Promise<{ ok: T } | { error: true }> {
  try {
    return { ok: await run() }
  } catch {
    return { error: true }
  }
}

function openFile(text: string): unknown {
  return attempt(() => {
    const parsed: unknown = JSON.parse(text)
    if (!isVilFile(parsed) || isVilFileV1(parsed)) throw new Error('refused')
    let state = emptyState()
    const { loadPipetteFile } = renderHook(() => useKeyboardLoaders(
      (update) => {
        state = typeof update === 'function' ? update(state) : update
      },
      { qmkSettingsBaselineRef: { current: {} } } as never,
    ))
    loadPipetteFile(parsed)
    const pipette = JSON.stringify(persistence(state).serialize(), null, 2)
    return { state: pooledState(state), pipette: pooled(pipette) }
  })
}

async function open(): Promise<unknown> {
  const made = ['5', '6'].flatMap((p) => {
    const { states } = JSON.parse(readFileSync(join(FIXTURES, `files-${p}.json`), 'utf8')) as Made
    return states.flatMap((s) => [
      { name: `${s.name}-${p}.pipette`, from: p, state: s.name, field: 'pipette', text: s.pipette },
      { name: `${s.name}-${p}.vil`, from: p, state: s.name, field: 'vil', text: s.vil },
    ])
  })
  const others = otherFiles().map((f) => ({ ...f, from: '', state: '', field: '' }))
  const cases = []
  // Loading a `.pipette` file adds its keyboard's names to the tables for
  // good, so the files are all read and applied before one is loaded.
  const toOpen: { entry: Record<string, unknown>; text: string }[] = []
  for (const file of [...made, ...others]) {
    connect()
    const vil = await load(file.text)
    const current = virtualState()
    const entry: Record<string, unknown> = {
      name: file.name,
      // The text of a made file is in its files fixture.
      ...(file.from ? { from: file.from, state: file.state, field: file.field } : { text: file.text }),
      loaded: vil ? JSON.stringify(vil) : null,
      asked: (vil && askedMacros(file.text)) ?? [],
    }
    if (vil) entry.apply = await apply(vil, current)
    if (file.field !== 'vil') toOpen.push({ entry, text: file.text })
    cases.push(entry)
  }
  connect()
  const vil = JSON.parse(made.find((f) => f.name === 'rich-6.pipette')!.text) as VilFile
  const dummy = { ...virtualState(), isDummy: true }
  const fewQsids = { ...virtualState(), supportedQsids: new Set([2, 7, 99]) }
  const locked = { ...virtualState(), unlockStatus: { unlocked: false, inProgress: false, keys: [] as [number, number][] } }
  const short = { ...vil, macros: [], layerNames: undefined }
  const special = [
    { name: 'dummy', vil, state: dummy, fail: -1 },
    { name: 'dummyNoMacros', vil: short, state: dummy, fail: -1 },
    { name: 'fewQsids', vil, state: fewQsids, fail: -1 },
    { name: 'locked', vil, state: locked, fail: -1 },
    { name: 'noMacros', vil: short, state: virtualState(), fail: -1 },
    { name: 'rollback', vil, state: richState(), fail: 300 },
    { name: 'rollbackShortMacros', vil, state: { ...virtualState(), macroBuffer: [65, 66, 0] }, fail: 290 },
  ]
  const applied = []
  for (const c of special) {
    const input = JSON.stringify(c.vil)
    connect()
    applied.push({
      name: c.name,
      vil: input,
      current: stateJson(c.state),
      fail: c.fail,
      apply: await apply(JSON.parse(input) as VilFile, c.state, c.fail),
    })
  }
  for (const { entry, text } of toOpen) entry.opened = openFile(text)
  return { current: stateJson(virtualState()), cases, applied, pool }
}

/** Snapshots that do not say all an export needs. */
function snapshotCases(): unknown {
  connect()
  const state = richState()
  const good = persistence(state).serialize()
  const definition = good.definition!
  const files: VilFile[] = [
    { ...good, version: undefined, definition: undefined, vialProtocol: undefined, viaProtocol: undefined },
    { ...good, viaProtocol: undefined, vialProtocol: -1 },
    { ...good, macroJson: undefined, layerNames: undefined },
  ]
  return files.map((file) => {
    const vil = JSON.parse(JSON.stringify(file)) as VilFile
    const macroCount = snapshotMacroCount(vil)
    const protocols = isKnownVialProtocol(vil.vialProtocol)
      ? { macroCount, vialProtocol: vil.vialProtocol, viaProtocol: vil.viaProtocol ?? 9 }
      : { macroCount, vialProtocol: PROTOCOL, viaProtocol: 9 }
    return { vil: JSON.stringify(vil), definition, ...snapshotExports(vil, definition, protocols) }
  })
}

async function main(): Promise<void> {
  if (phase === 'make') {
    connect()
    const states = [
      filesOf('virtual', virtualState()),
      filesOf('rich', richState()),
      filesOf('parsed', parsedState()),
      filesOf('full', fullState()),
      filesOf('encoder', encoderState()),
    ]
    const macros = macroCases()
    const definitions = definitionCases()
    const entries = entryCases()
    const conversions = conversionCases()
    const vialGui = vialGuiCases()
    // Last: the snapshot without named macros connects 128 macro keys, and a
    // name once connected stays known to the TypeScript.
    const oldHex = await oldHexCases()
    const snapshots = snapshotCases()
    write(`files-${PROTOCOL}.json`, {
      states, snapshots, definitions, oldHex, macros, entries, conversions, vialGui, pool,
    })
  } else {
    write(`open-${PROTOCOL}.json`, await open())
  }
}

await main()
