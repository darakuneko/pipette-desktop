// SPDX-License-Identifier: GPL-2.0-or-later
// Records the goldens of pipette-mcp-tools from the MCP tools of the web app
// (src/renderer/mcp/): what each answers, what each write asks to approve and
// what it then writes, on the same keyboard states and the same analytics
// rows the Rust tests build.
//
// The analytics tools read the database, which only the Rust side holds: the
// answers of window.vialAPI come from the crate's `answer_queries` example.
// Run from the repository root:
//   (cd src-tauri && cargo build -p pipette-mcp-tools --example answer_queries)
//   TZ=UTC PIPETTE_ANSWER_QUERIES=<path of the built example> \
//     npx tsx scripts/port-goldens/pipette-mcp-tools.ts

import { spawn } from 'node:child_process'
import { writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { createInterface } from 'node:readline'
import { fileURLToPath } from 'node:url'

process.env.TZ = 'UTC'
Object.assign(globalThis, { __APP_VERSION__: '1.2.3' })

const SCRIPT = fileURLToPath(import.meta.url)
const ROOT = resolve(SCRIPT, '../../..')
const FIXTURES = join(ROOT, 'src-tauri/crates/pipette-mcp-tools/tests/fixtures')
const NOW = Date.parse('2026-06-15T12:00:00Z')

type Json = Record<string, unknown>

const vialAPI: Record<string, (...args: unknown[]) => Promise<unknown>> = {}
const unmocked = (name: string) => async () => { throw new Error(`no answer for ${name}`) }
const api = new Proxy(vialAPI, { get: (target, name: string) => target[name] ?? unmocked(name) })
// jsPDF takes its globals from window.
Object.assign(globalThis, { window: { vialAPI: api, atob, btoa, dispatchEvent: () => true, addEventListener: () => {}, removeEventListener: () => {} } })

const { runMcpTool } = await import('../../src/renderer/mcp/mcp-tool-registry')
const { emptyState } = await import('../../src/renderer/hooks/keyboard-types')
const { recreateKeyboardKeycodes } = await import('../../src/shared/keycodes/keycodes')
const { parseKle } = await import('../../src/shared/kle/kle-parser')

// --- keyboard states ---

const ENCODER = '\n\n\n\n\n\n\n\n\ne'

const BASIC = {
  uid: '0x1234ABCD',
  deviceName: 'Golden Board USB',
  vialProtocol: 6,
  viaProtocol: 9,
  definition: {
    name: 'Golden Board',
    matrix: { rows: 2, cols: 3 },
    lighting: 'qmk_backlight_rgblight',
    layouts: {
      labels: ['Split Space', ['Bottom Row', 'ANSI', 'ISO', 'WKL']],
      keymap: [
        ['0,0', '0,1', '0,2', `0,0${ENCODER}`, `0,1${ENCODER}`],
        ['1,0\n\n\n0,0', '1,1\n\n\n0,1', '1,2\n\n\n1,0', '1,2\n\n\n1,1'],
      ],
    },
  },
  layers: 2,
  rows: 2,
  cols: 3,
  // KC_A KC_B LT1(KC_SPACE) / MO(1) TD(0) M0, then KC_1 and transparent keys.
  keymap: {
    '0,0,0': 0x04, '0,0,1': 0x05, '0,0,2': 0x412c, '0,1,0': 0x5221, '0,1,1': 0x5700, '0,1,2': 0x7700,
    '1,0,0': 0x1e, '1,0,1': 0x01, '1,0,2': 0x00, '1,1,0': 0x01, '1,1,1': 0x01, '1,1,2': 0x01,
  },
  encoderCount: 1,
  encoderLayout: { '0,0,0': 0x80, '0,0,1': 0x81, '1,0,0': 0x04, '1,0,1': 0x05 },
  layoutOptions: 0,
  macroCount: 2,
  macroBufferSize: 40,
  macroBuffer: [72, 105, 0, 1, 1, 4, 0, ...new Array<number>(33).fill(0)],
  dynamicCounts: { tapDance: 2, combo: 2, keyOverride: 1, altRepeatKey: 1, featureFlags: 0 },
  tapDanceEntries: [
    { onTap: 0x04, onHold: 0xe0, onDoubleTap: 0x05, onTapHold: 0, tappingTerm: 200 },
    { onTap: 0, onHold: 0, onDoubleTap: 0, onTapHold: 0, tappingTerm: 0 },
  ],
  comboEntries: [
    { key1: 0x04, key2: 0x05, key3: 0, key4: 0, output: 0x29 },
    { key1: 0, key2: 0, key3: 0, key4: 0, output: 0 },
  ],
  keyOverrideEntries: [
    { triggerKey: 0x04, replacementKey: 0x05, layers: 0xffff, triggerMods: 2, negativeMods: 0, suppressedMods: 2, options: 7, enabled: true },
  ],
  altRepeatKeyEntries: [{ lastKey: 0x04, altKey: 0x05, allowedMods: 0, options: 0, enabled: false }],
  supportedQsids: [1, 7, 21],
  qmkSettingsValues: { 1: [0], 7: [200, 0], 21: [2, 0, 0, 0] },
  layerNames: ['Base', ''],
  lighting: {
    backlightBrightness: 100, backlightEffect: 0, rgblightBrightness: 128, rgblightEffect: 6,
    rgblightEffectSpeed: 1, rgblightHue: 10, rgblightSat: 20,
    vialRGBVersion: null, vialRGBMode: 0, vialRGBSpeed: 0, vialRGBHue: 0, vialRGBSat: 0, vialRGBVal: 0,
    vialRGBMaxBrightness: 0, vialRGBSupported: [] as number[],
  },
}

const RGB = {
  ...BASIC,
  definition: { ...BASIC.definition, lighting: 'vialrgb', layouts: { keymap: BASIC.definition.layouts.keymap } },
  layoutOptions: -1,
  encoderCount: 0,
  encoderLayout: {},
  lighting: {
    ...BASIC.lighting,
    vialRGBVersion: 1, vialRGBMode: 2, vialRGBSpeed: 30, vialRGBHue: 40, vialRGBSat: 50, vialRGBVal: 60,
    vialRGBMaxBrightness: 200, vialRGBSupported: [0, 2, 13, 29],
  },
}

const STATES = { basic: BASIC, rgb: RGB }
type StateName = keyof typeof STATES

function keyboardState(name: StateName): Json {
  const s = STATES[name]
  const { lighting, deviceName: _, ...rest } = s
  return {
    ...emptyState(),
    ...structuredClone(rest),
    ...structuredClone(lighting),
    layout: parseKle(s.definition.layouts.keymap),
    keymap: new Map(Object.entries(s.keymap)),
    encoderLayout: new Map(Object.entries(s.encoderLayout)),
    supportedQsids: new Set(s.supportedQsids),
    qmkSettingsValues: structuredClone(s.qmkSettingsValues),
    unlockStatus: { unlocked: true, inProgress: false, keys: [] },
    unlockStatusKnown: true,
    parsedMacros: null,
  }
}

/** The `.pipette` file of a state (serialize of useKeyboardPersistence.ts). */
async function serialize(state: Json): Promise<Json> {
  const { splitMacroBuffer, deserializeMacro, macroActionsToJson } = await import('../../src/shared/macro')
  const s = state as Json & { macroBuffer: number[]; macroCount: number; vialProtocol: number }
  const macros = splitMacroBuffer(s.macroBuffer, s.macroCount).map((m) => deserializeMacro(m, s.vialProtocol))
  return {
    version: 2,
    uid: state.uid,
    keymap: Object.fromEntries(state.keymap as Map<string, number>),
    encoderLayout: Object.fromEntries(state.encoderLayout as Map<string, number>),
    macros: s.macroBuffer,
    layoutOptions: state.layoutOptions,
    tapDance: state.tapDanceEntries,
    combo: state.comboEntries,
    keyOverride: state.keyOverrideEntries,
    altRepeatKey: state.altRepeatKeyEntries,
    qmkSettings: state.qmkSettingsValues,
    macroJson: macros.map((m) => JSON.parse(macroActionsToJson(m)) as unknown),
    layerNames: state.layerNames,
    viaProtocol: state.viaProtocol,
    vialProtocol: state.vialProtocol,
    featureFlags: (state.dynamicCounts as { featureFlags: number }).featureFlags,
    definition: state.definition,
  }
}

function useKeycodesOf(name: StateName): void {
  const s = STATES[name]
  recreateKeyboardKeycodes({
    vialProtocol: s.vialProtocol,
    layers: s.layers,
    macroCount: s.macroCount,
    tapDanceCount: s.dynamicCounts.tapDance,
    customKeycodes: null,
    midi: '',
    supportedFeatures: new Set(['persistent_default_layer', 'repeat_key']),
  })
}

// --- the registry over a state ---

interface Run {
  response: unknown
  request?: unknown
  writes: unknown[]
}

async function run(tool: string, args: unknown, name: StateName | null): Promise<Run> {
  const writes: unknown[] = []
  let request: unknown
  let state: Json | null = null
  let current: Json | null = null
  if (name) {
    useKeycodesOf(name)
    state = keyboardState(name)
    current = await serialize(state)
  }
  const call = (method: string) => async (...params: unknown[]) => { writes.push([method, ...params]) }
  const actions = new Proxy({}, {
    get: (_, method: string) => {
      if (method === 'serialize') return () => structuredClone(current)
      if (method === 'pendingMacroWrites') return () => null
      if (method === 'applyVilFile') return async (vil: unknown) => { writes.push([method, vil]); return { ok: true } }
      if (method === 'setMacroBuffer') return async (buffer: unknown) => { writes.push([method, buffer]) }
      if (method === 'setLayerName') {
        return (layer: number, layerName: string) => { writes.push([method, layer, layerName]); savedName = [layer, layerName] }
      }
      return call(method)
    },
  })
  let savedName: [number, string] | null = null
  const settings = structuredClone(SETTINGS)
  vialAPI.pipetteSettingsGet = async () => {
    const out = structuredClone(settings) as Json & { layerNames: string[] }
    if (savedName) out.layerNames[savedName[0]] = savedName[1]
    return out
  }
  vialAPI.pipetteSettingsPatch = async (uid, patch) => { writes.push(['pipetteSettingsPatch', uid, patch]); return { success: true } }
  vialAPI.mcpBackupSave = async () => ({ success: true, entry: { id: 'backup' } })
  vialAPI.getUnlockStatus = async () => ({ unlocked: true, inProgress: false, keys: [] })
  vialAPI.qmkSettingsSet = async (...params) => { writes.push(['qmkSettingsSet', ...params]) }
  vialAPI.saveLighting = async () => { writes.push(['saveLighting']) }
  vialAPI.snapshotStoreLoad = async (_uid, id) => {
    const text = SNAPSHOTS[id as string]
    return text === undefined ? { success: false, error: 'Entry not found' } : { success: true, data: text }
  }
  const response = await runMcpTool(tool, args, {
    keyboard: () => (name && state ? { state: state as never, deviceName: STATES[name].deviceName } : null),
    now: () => NOW,
    writer: {
      actions: () => actions as never,
      approve: async (asked) => { request = asked; return 'approved' },
      endApproval: () => {},
      clearKeymapHistory: () => {},
    },
  })
  const answer = response as { result?: Json }
  if (answer.result) delete answer.result.backupId
  return { response, request, writes }
}

const SETTINGS = {
  layerNames: ['Base', ''],
  analyze: { fingerAssignments: { '0,0': 'left-ring' }, goalDays: 2, goalKeystrokes: 100 },
}

// --- the saved copies restore_snapshot and diff_snapshot read ---

function snapshotOf(change: (file: Json) => void): Promise<string> {
  useKeycodesOf('basic')
  return serialize(keyboardState('basic')).then((file) => {
    const copy = structuredClone(file)
    change(copy)
    return JSON.stringify(copy, null, 2)
  })
}

const SNAPSHOTS: Record<string, string> = {
  same: await snapshotOf(() => {}),
  changed: await snapshotOf((f) => {
    const keymap = f.keymap as Record<string, number>
    keymap['0,0,0'] = 0x07
    keymap['1,0,0'] = 0x1f
    keymap['0,5,5'] = 0x07
    ;(f.encoderLayout as Record<string, number>)['0,0,0'] = 0x04
    f.layoutOptions = 1
    f.layerNames = ['Main', 'Fn', 'Extra']
    ;(f.combo as Json[])[1] = { key1: 0x06, key2: 0x07, key3: 0, key4: 0, output: 0x29 }
    ;(f.tapDance as Json[]).push({ onTap: 0x04, onHold: 0, onDoubleTap: 0, onTapHold: 0, tappingTerm: 100 })
    f.macros = [72, 0, 1, 1, 5, 0]
    f.macroJson = [[['text', 'H']], [['tap', 'KC_B']]]
    f.qmkSettings = { 1: [1], 7: [180], 99: [1] }
  }),
  otherProtocol: await snapshotOf((f) => {
    f.vialProtocol = 5
    // MO(1) and LT1(KC_SPACE) as protocol 5 numbers them.
    const keymap = f.keymap as Record<string, number>
    keymap['0,1,0'] = 0x5101
    keymap['0,0,0'] = 0x07
  }),
  older: await snapshotOf((f) => {
    delete f.version
    delete f.definition
    ;(f.keymap as Record<string, number>)['0,0,0'] = 0x07
  }),
  tooLong: await snapshotOf((f) => {
    f.macros = [...new Array<number>(60).fill(65), 0]
    delete f.macroJson
  }),
  noKeymap: '{}',
}

// --- cases ---

const key = (layer: number, row: number, col: number, keycode: unknown) => ({ layer, row, col, keycode })
const combo = { index: 1, keys: ['KC_C', 'KC_D'], output: 'MO(1)' }
const tapDance = { index: 1, on_tap: 'KC_A', on_hold: 'KC_LCTRL', on_double_tap: 'KC_NO', on_tap_hold: 'QK_BOOT', tapping_term: 250 }
const override = {
  index: 0, trigger_key: 'KC_C', replacement_key: 'KC_D', layers: 3, trigger_mods: 1, negative_mods: 0,
  suppressed_mods: 1, options: 7, enabled: false,
}
const altRepeat = { index: 0, last_key: 'KC_C', alt_key: 'KC_D', allowed_mods: 5, options: 3, enabled: true }

type Case = [string, unknown, StateName | null]

const reads = (state: StateName): Case[] => [
  'get_status', 'get_keymap', 'get_dynamic_entries', 'get_macros', 'get_qmk_settings', 'get_lighting',
  'get_encoders', 'get_layout_options',
].map((tool) => [tool, {}, state])

const CASES: Case[] = [
  ...reads('basic'),
  ...reads('rgb'),
  ['get_status', {}, null],
  ['get_keymap', {}, null],
  ['get_keymap', { layer: 1 }, 'basic'],
  ['get_keymap', { layer: 2 }, 'basic'],
  ['get_keymap', { layer: 32 }, 'basic'],
  ['get_keymap', { layer: '1' }, 'basic'],
  ['get_keymap', [], 'basic'],
  ['diff_snapshot', { id: 'changed' }, 'basic'],
  ['diff_snapshot', { id: 'otherProtocol' }, 'basic'],
  ['diff_snapshot', { id: 'noKeymap' }, 'basic'],
  ['diff_snapshot', { id: 'missing' }, 'basic'],
  ['diff_snapshot', {}, 'basic'],

  ['set_keys', { changes: [key(0, 0, 0, 'KC_Z'), key(0, 0, 1, 'KC_B'), key(1, 1, 2, ' LT1(KC_A) ')] }, 'basic'],
  ['set_keys', { changes: [key(0, 0, 0, 'KC_A')] }, 'basic'],
  ['set_keys', { changes: [key(0, 0, 0, 'QK_BOOT'), key(0, 0, 1, 'XXXXXXX')] }, 'basic'],
  ['set_keys', { changes: [] }, 'basic'],
  ['set_keys', {}, 'basic'],
  ['set_keys', {}, null],
  ['set_keys', { changes: [1] }, 'basic'],
  ['set_keys', { changes: [key(2, 0, 0, 'KC_Z')] }, 'basic'],
  ['set_keys', { changes: [key(0, 2, 0, 'KC_Z')] }, 'basic'],
  ['set_keys', { changes: [{ layer: 0, col: 0, keycode: 'KC_Z' }] }, 'basic'],
  ['set_keys', { changes: [key(0, 0, 0, 'KC_Z'), key(0, 0, 0, 'KC_Y')] }, 'basic'],
  ['set_keys', { changes: [key(0, 0, 0, 'KC_NOPE')] }, 'basic'],
  ['set_keys', { changes: [key(0, 0, 0, 5)] }, 'basic'],
  ['set_layer_name', { layer: 1, name: 'Nav' }, 'basic'],
  ['set_layer_name', { layer: 0, name: 'Base' }, 'basic'],
  ['set_layer_name', { layer: 2, name: 'Nav' }, 'basic'],
  ['set_layer_name', { layer: 1, name: 'x'.repeat(65) }, 'basic'],
  ['set_layer_name', { layer: 1 }, 'basic'],
  ['set_finger_assignment', { assignments: { '0,0': null, '0,1': 'right-thumb' } }, 'basic'],
  ['set_finger_assignment', { assignments: { '0,0': 'left-ring' } }, 'basic'],
  ['set_finger_assignment', { assignments: { '0,9': 'left-ring' } }, 'basic'],
  ['set_finger_assignment', { assignments: { '0,0': 'toe' } }, 'basic'],
  ['set_finger_assignment', { assignments: {} }, 'basic'],
  ['set_combo', combo, 'basic'],
  ['set_combo', { index: 0, keys: ['KC_A', 'KC_B'], output: 'KC_ESCAPE' }, 'basic'],
  ['set_combo', { ...combo, keys: ['KC_A', 'KC_NO'] }, 'basic'],
  ['set_combo', { ...combo, keys: ['KC_A', 'KC_B', 'KC_C', 'KC_D', 'KC_E'] }, 'basic'],
  ['set_combo', { ...combo, index: 2 }, 'basic'],
  ['set_combo', { keys: [], output: 'KC_A' }, 'basic'],
  ['set_tap_dance', tapDance, 'basic'],
  ['set_tap_dance', { ...tapDance, tapping_term: 10001 }, 'basic'],
  ['set_tap_dance', { ...tapDance, on_hold: undefined }, 'basic'],
  ['set_key_override', override, 'basic'],
  ['set_key_override', { ...override, options: 64 }, 'basic'],
  ['set_key_override', { ...override, enabled: 'yes' }, 'basic'],
  ['set_alt_repeat_key', altRepeat, 'basic'],
  ['set_alt_repeat_key', { ...altRepeat, options: 8 }, 'basic'],
  ['set_macro', { index: 0, actions: [['text', 'ab'], ['tap', 'KC_A', 'KC_B'], ['down', 'KC_LSHIFT'], ['up', 'KC_LSHIFT'], ['delay', 100]] }, 'basic'],
  ['set_macro', { index: 1, actions: [['tap', 'KC_A']] }, 'basic'],
  ['set_macro', { index: 1, actions: [] }, 'basic'],
  ['set_macro', { index: 0, actions: [['text', 'a'.repeat(60)]] }, 'basic'],
  ['set_macro', { index: 0, actions: [['text', 'é']] }, 'basic'],
  ['set_macro', { index: 0, actions: [['tap', 'KC_NO']] }, 'basic'],
  ['set_macro', { index: 0, actions: [['tap']] }, 'basic'],
  ['set_macro', { index: 0, actions: [['delay', -1]] }, 'basic'],
  ['set_macro', { index: 0, actions: [['press', 'KC_A']] }, 'basic'],
  ['set_macro', { index: 0, actions: ['KC_A'] }, 'basic'],
  ['set_macro', { index: 2, actions: [] }, 'basic'],
  ['set_macro', { index: 0 }, 'basic'],
  ['set_qmk_setting', { qsid: 7, value: 180 }, 'basic'],
  ['set_qmk_setting', { qsid: 7, value: 200 }, 'basic'],
  ['set_qmk_setting', { qsid: 21, bit: 0, value: true }, 'basic'],
  ['set_qmk_setting', { qsid: 21, value: true }, 'basic'],
  ['set_qmk_setting', { name: 'tapping term', value: 500 }, 'basic'],
  ['set_qmk_setting', { qsid: 7, value: -1 }, 'basic'],
  ['set_qmk_setting', { qsid: 7, value: true }, 'basic'],
  ['set_qmk_setting', { qsid: 21, bit: 1, value: 1 }, 'basic'],
  ['set_qmk_setting', { qsid: 2, value: 1 }, 'basic'],
  ['set_qmk_setting', { qsid: 7, name: 'Tapping Term', value: 1 }, 'basic'],
  ['set_qmk_setting', { value: 1 }, 'basic'],
  ['set_lighting', { backlight: { brightness: 10, breathing: true } }, 'basic'],
  ['set_lighting', { backlight: { brightness: 100 } }, 'basic'],
  ['set_lighting', { rgblight: { brightness: 1, effect: 15, effect_speed: 2, hue: 99 } }, 'basic'],
  ['set_lighting', { rgblight: { saturation: 3 } }, 'basic'],
  ['set_lighting', { rgblight: { effect: 37 } }, 'basic'],
  ['set_lighting', { rgblight: { brightness: 256 } }, 'basic'],
  ['set_lighting', { vialrgb: { mode: 2 } }, 'basic'],
  ['set_lighting', { backlight: 1 }, 'basic'],
  ['set_lighting', {}, 'basic'],
  ['set_lighting', { vialrgb: { mode: 13, speed: 1, hue: 2, saturation: 3, brightness: 200 } }, 'rgb'],
  ['set_lighting', { vialrgb: { speed: 31 } }, 'rgb'],
  ['set_lighting', { vialrgb: { mode: 1 } }, 'rgb'],
  ['set_lighting', { vialrgb: { brightness: 201 } }, 'rgb'],
  ['set_lighting', { rgblight: { hue: 1 } }, 'rgb'],
  ['set_encoder', { layer: 0, index: 0, direction: 'cw', keycode: 'KC_A' }, 'basic'],
  ['set_encoder', { layer: 1, index: 0, direction: 'ccw', keycode: 'KC_B' }, 'basic'],
  ['set_encoder', { layer: 0, index: 1, direction: 'cw', keycode: 'KC_A' }, 'basic'],
  ['set_encoder', { layer: 0, index: 0, direction: 'up', keycode: 'KC_A' }, 'basic'],
  ['set_encoder', { layer: 0, index: 0, direction: 'cw', keycode: 'KC_A' }, 'rgb'],
  ['set_layout_options', { option: 0, value: true }, 'basic'],
  ['set_layout_options', { option: 'bottom row', value: 2 }, 'basic'],
  ['set_layout_options', { option: 'Split Space', value: false }, 'basic'],
  ['set_layout_options', { option: 1, value: 3 }, 'basic'],
  ['set_layout_options', { option: 0, value: 1 }, 'basic'],
  ['set_layout_options', { option: 2, value: 0 }, 'basic'],
  ['set_layout_options', { option: 0, value: true }, 'rgb'],
  ['restore_snapshot', { id: 'same' }, 'basic'],
  ['restore_snapshot', { id: 'changed' }, 'basic'],
  ['restore_snapshot', { id: 'otherProtocol' }, 'basic'],
  ['restore_snapshot', { id: 'older' }, 'basic'],
  ['restore_snapshot', { id: 'tooLong' }, 'basic'],
  ['restore_snapshot', { id: 'noKeymap' }, 'basic'],
  ['restore_snapshot', { id: 'missing' }, 'basic'],
  ['restore_snapshot', { id: 'same', source: 'cloud' }, 'basic'],
  ['restore_snapshot', {}, 'basic'],
]

const cases = []
for (const [tool, args, state] of CASES) {
  // Arguments reach the app as JSON.
  const sent = JSON.parse(JSON.stringify(args)) as unknown
  cases.push({ tool, args: sent, state, ...(await run(tool, sent, state)) })
}
const keyboard = { now: NOW, states: STATES, settings: SETTINGS, snapshots: SNAPSHOTS, cases }
writeFileSync(join(FIXTURES, 'keyboard.json'), `${JSON.stringify(keyboard, null, 1)}\n`)
console.log(`${cases.length} keyboard cases`)

// --- analytics ---

const UID = '0x1234ABCD'
const DAY = 86_400_000
const MINUTE = 60_000

function rows(): string {
  const out: Json[] = []
  const row = (id: string, kind: string, payload: Json) => out.push({ id, kind, updated_at: 1, payload })
  const scope = (id: string, machineHash: string) => row(id, 'scope', {
    id, machineHash, osPlatform: 'linux', osRelease: '6.8.0', osArch: 'x64', keyboardUid: UID,
    keyboardVendorId: 1, keyboardProductId: 2, keyboardProductName: 'Golden Board',
  })
  scope('own', 'OWN')
  scope('other', 'other-machine')
  const interval = { intervalAvgMs: 150, intervalMinMs: 50, intervalP25Ms: 90, intervalP50Ms: 140, intervalP75Ms: 200, intervalMaxMs: 900 }
  let n = 0
  const tags = { appName: 'secret-app', typingTest: null, runId: 'secret-run' }
  const minute = (daysAgo: number, back: number) => NOW - daysAgo * DAY - back * MINUTE
  for (const daysAgo of [0, 1, 2, 3, 8, 9, 40]) {
    for (let m = 0; m < 3; m++) {
      const at = minute(daysAgo, 10 + m)
      n += 1
      row(`s${n}`, 'minute-stats', { scopeId: 'own', minuteTs: at, keystrokes: 100 + daysAgo * 10 + m, activeMs: 30_000, ...interval, ...tags })
    }
  }
  // Another computer, and hours of different speed for the fatigue figure.
  row('o1', 'minute-stats', { scopeId: 'other', minuteTs: minute(1, 70), keystrokes: 50, activeMs: 40_000, ...interval, ...tags })
  for (let hour = 2; hour < 8; hour++) {
    for (let m = 0; m < 6; m++) {
      n += 1
      row(`h${n}`, 'minute-stats', { scopeId: 'own', minuteTs: minute(4, hour * 60 + m), keystrokes: 400 - hour * 30, activeMs: 60_000, ...interval, ...tags })
    }
  }
  const cell = (id: string, scopeId: string, daysAgo: number, layer: number, r: number, c: number, keycode: number, count: number, tap: number, hold: number, hist?: number[]) =>
    row(id, 'matrix-minute', {
      scopeId, minuteTs: minute(daysAgo, 10), row: r, col: c, layer, keycode, count, tapCount: tap, holdCount: hold,
      ...(hist ? { dh: hist, ds: 1000, dq: 100_000 } : {}), ...tags,
    })
  cell('c1', 'own', 0, 0, 0, 0, 0x04, 120, 0, 0)
  cell('c2', 'own', 0, 0, 0, 1, 0x05, 80, 0, 0)
  cell('c3', 'own', 1, 0, 0, 2, 0x412c, 300, 250, 50, [40, 100, 80, 20, 5, 3, 2, 0])
  cell('c4', 'own', 1, 0, 1, 0, 0x5221, 40, 0, 40)
  cell('c5', 'own', 2, 1, 0, 0, 0x1e, 30, 0, 0)
  cell('c6', 'other', 1, 0, 0, 0, 0x04, 7, 0, 0)
  cell('c7', 'own', 3, 0, 1, 2, 0x7700, 2, 0, 0)
  // Backspace, which the error share counts.
  cell('c8', 'own', 2, 0, 1, 1, 0x2a, 25, 0, 0)
  const gram = (c: number, avg: number) => ({ c, h: [0, c, 0, 0, 0, 0, 0, 0], s: c * avg, sq: c * avg * avg, oc: 1, on: 4 })
  row('g1', 'bigram-minute', { scopeId: 'own', minuteTs: minute(0, 10), bigrams: { '4_5': gram(600, 150), '4_4': gram(300, 210), '5_16684': gram(250, 95), '16684_4': gram(10, 400) }, ...tags })
  row('g2', 'bigram-minute', { scopeId: 'other', minuteTs: minute(1, 70), bigrams: { '4_5': gram(30, 120) }, ...tags })
  for (const [id, start, length] of [['x1', minute(0, 60), 10 * MINUTE], ['x2', minute(2, 300), 45 * MINUTE], ['x3', minute(40, 30), 2 * MINUTE]] as const) {
    row(id, 'session', { id, scopeId: 'own', startMs: start, endMs: start + length })
  }
  return out.map((line) => `${JSON.stringify(line)}\n`).join('')
}

const analyticsData = {
  uid: UID,
  rows: rows(),
  keymapSnapshot: {
    uid: UID, productName: 'Golden Board', savedAt: NOW - 100 * DAY, layers: 2, matrix: { rows: 2, cols: 3 },
    keymap: [
      [['KC_A', 'KC_B', 'LT1(KC_SPACE)'], ['MO(1)', 'KC_C', 'M0']],
      [['KC_1', 'KC_TRNS', 'KC_NO'], ['KC_TRNS', 'KC_TRNS', 'KC_TRNS']],
    ],
    layout: parseKle(BASIC.definition.layouts.keymap),
    vialProtocol: 6,
  },
  settings: SETTINGS,
}

const bin = process.env.PIPETTE_ANSWER_QUERIES
if (!bin) throw new Error('PIPETTE_ANSWER_QUERIES must be the built answer_queries example')
const child = spawn(bin, [], { stdio: ['pipe', 'pipe', 'inherit'], env: { ...process.env, TZ: 'UTC' } })
const lines = createInterface({ input: child.stdout })
const waiting: ((line: string) => void)[] = []
lines.on('line', (line) => waiting.shift()?.(line))
function ask(message: unknown): Promise<unknown> {
  child.stdin.write(`${JSON.stringify(message)}\n`)
  return new Promise((answer) => waiting.push((line) => answer(JSON.parse(line))))
}
await ask(['load', analyticsData])
for (const name of [
  'typingAnalyticsListKeyboards', 'typingAnalyticsGetKeymapSnapshotForRange', 'typingAnalyticsGetMatrixHeatmapForRange',
  'typingAnalyticsGetBigramAggregateForRange', 'typingAnalyticsListRolloverMinutes', 'typingAnalyticsListDurationCells',
  'typingAnalyticsGetLayoutComparisonForRange',
  ...['ListItems', 'ListLayerUsage', 'ListMatrixCells', 'ListMinuteStats', 'ListSessions', 'ListBksMinute', 'GetPeakRecords']
    .flatMap((base) => [`typingAnalytics${base}`, `typingAnalytics${base}Local`]),
]) {
  vialAPI[name] = (...params) => ask([name, params])
}

const change = (row: number, col: number, keycode: string) => ({ row, col, keycode })
const ANALYTICS_CASES: [string, Json][] = [
  ['list_keyboards', {}],
  ...[
    'get_typing_summary', 'get_wpm_trend', 'get_key_heatmap', 'get_bigram_stats', 'get_ergonomics',
    'get_layer_usage', 'get_tapping_term_analysis', 'get_rollover', 'get_typing_profile', 'get_weekly_report',
    'get_streak_goal',
  ].flatMap((tool): [string, Json][] => [
    [tool, { uid: UID }],
    [tool, { uid: UID, device_scope: 'own', range: 'all' }],
    [tool, { uid: UID, range: '7d' }],
    [tool, { uid: '0xNONE' }],
  ]),
  ['get_typing_summary', { uid: UID, range: { since: '2026-06-06', until: '2026-06-14' } }],
  ['get_typing_summary', { uid: UID, range: { since: '2026-02-30' } }],
  ['get_typing_summary', { uid: UID, range: { since: '2026-06-20' } }],
  ['get_typing_summary', { uid: UID, range: '1d' }],
  ['get_typing_summary', { uid: UID, device_scope: 'mine' }],
  ['get_typing_summary', {}],
  ['get_wpm_trend', { uid: UID, granularity: 'week', range: 'all' }],
  ['get_wpm_trend', { uid: UID, granularity: 'month' }],
  ['get_key_heatmap', { uid: UID, layer: 1 }],
  ['get_key_heatmap', { uid: UID, limit: 2 }],
  ['get_key_heatmap', { uid: UID, limit: 201 }],
  ['get_bigram_stats', { uid: UID, limit: 2 }],
  ['compare_layouts', { uid: UID, changes: [change(0, 0, 'KC_B'), change(0, 1, 'KC_A')] }],
  ['compare_layouts', { uid: UID, changes: [change(0, 0, 'KC_Z')] }],
  ['compare_layouts', { uid: UID, changes: [change(0, 0, 'KC_B')] }],
  ['compare_layouts', { uid: UID, changes: [change(1, 0, 'KC_A')] }],
  ['compare_layouts', { uid: UID, changes: [change(2, 0, 'KC_A')] }],
  ['compare_layouts', { uid: UID, changes: [change(0, 0, 'NOPE')] }],
  ['compare_layouts', { uid: UID }],
]

const analyticsCases = []
for (const [tool, args] of ANALYTICS_CASES) {
  useKeycodesOf('basic')
  vialAPI.pipetteSettingsGet = async (uid) => (uid === UID ? structuredClone(SETTINGS) : null)
  const response = await runMcpTool(tool, args, { keyboard: () => null, now: () => NOW })
  analyticsCases.push({ tool, args, response })
}
child.stdin.end()
writeFileSync(join(FIXTURES, 'analytics.json'), `${JSON.stringify({ now: NOW, data: analyticsData, cases: analyticsCases }, null, 1)}\n`)
console.log(`${analyticsCases.length} analytics cases`)
