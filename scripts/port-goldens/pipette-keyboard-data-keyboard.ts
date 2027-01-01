// SPDX-License-Identifier: GPL-2.0-or-later
// The keyboard the file recordings are made with: the virtual one, its
// definition from src-tauri/crates/pipette-ui/tests/fixtures/definitions/gpk60-63r-definition.json and its
// contents from
// src-tauri/crates/pipette-virtual-device/data/default_dataset.rs, at the
// Vial protocol the process was started with, and the states made of it.

import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { emptyState, type KeyboardState } from '../../src/renderer/hooks/keyboard-types'
import { parseDefinitionLayout } from '../../src/shared/kle/definition-layout'
import { deserialize, recreateKeyboardKeycodes } from '../../src/shared/keycodes/keycodes'
import { convertKeycode, isKnownVialProtocol } from '../../src/shared/keycodes/convert-keycode'
import { serializeAllMacros, splitMacroBuffer, type MacroAction } from '../../src/shared/macro'
import type { KeyboardDefinition, VilFile } from '../../src/shared/types/protocol'
import { ROOT } from './pipette-keyboard-data-common'

export const PROTOCOL = Number(process.argv[3])

const DEFINITION = JSON.parse(
  readFileSync(join(ROOT, 'src-tauri/crates/pipette-ui/tests/fixtures/definitions/gpk60-63r-definition.json'), 'utf8'),
) as KeyboardDefinition

export const ENCODER_DEFINITION: KeyboardDefinition = {
  name: 'Encoder ✓',
  matrix: { rows: 2, cols: 3 },
  layouts: {
    keymap: [
      ['0,0', '0,1', '0,2'],
      ['1,0', '1,1', '1,2'],
      ['0,0\n\n\n\n\n\n\n\n\ne', '0,1\n\n\n\n\n\n\n\n\ne', '1,0\n\n\n\n\n\n\n\n\ne', '1,1\n\n\n\n\n\n\n\n\ne'],
    ],
  },
  customKeycodes: DEFINITION.customKeycodes,
}

const FEATURES = ['caps_word', 'layer_lock', 'repeat_key', ...(PROTOCOL >= 5 ? ['persistent_default_layer'] : [])]

/** Connects the keyboard the states are of, with `layers` layers. */
export function connect(layers = 4): void {
  recreateKeyboardKeycodes({
    vialProtocol: PROTOCOL,
    layers,
    macroCount: 16,
    tapDanceCount: 32,
    customKeycodes: DEFINITION.customKeycodes ?? null,
    midi: '',
    supportedFeatures: new Set(FEATURES),
  })
}

const DATASET = readFileSync(
  join(ROOT, 'src-tauri/crates/pipette-virtual-device/data/default_dataset.rs'), 'utf8',
)

function datasetNumbers(name: string): number[] {
  const body = new RegExp(`const ${name}[^=]*= \\[([^\\]]*)\\]`).exec(DATASET)?.[1] ?? ''
  return body.split(',').map((s) => s.trim()).filter(Boolean).map(Number)
}

function datasetEntry(name: string): Record<string, number | boolean> {
  const body = new RegExp(`const ${name}[^{]*\\{([^}]*)\\}`).exec(DATASET)?.[1] ?? ''
  return Object.fromEntries(body.split(',').map((s) => s.trim()).filter(Boolean).map((line) => {
    const [field, value] = line.split(':').map((s) => s.trim())
    const camel = field.replace(/_([a-z])/g, (_, c: string) => c.toUpperCase()).replace(/_(\d)/g, '$1')
    return [camel, value === 'true' ? true : value === 'false' ? false : Number(value)]
  }))
}

const QMK_VALUES: Record<string, number[]> = {
  1: [0], 2: [50, 0], 3: [0], 4: [175, 0], 5: [5], 6: [136, 19], 7: [200, 0], 9: [10, 0], 10: [20, 0],
  11: [8, 0], 12: [10, 0], 13: [30, 0], 14: [10, 0], 15: [80, 0], 16: [8, 0], 17: [40, 0], 18: [0, 0],
  19: [80, 0], 20: [5], 21: [0, 0, 0, 0], 22: [0], 23: [0], 24: [0], 25: [200, 0], 26: [0], 27: [0, 0],
}

const code = (v: number): number => convertKeycode(v, 6, PROTOCOL)

function entries<T>(sample: string, empty: Record<string, number | boolean>, keys: string[]): T[] {
  const first = Object.fromEntries(Object.entries(datasetEntry(sample)).map(
    ([field, value]) => [field, keys.includes(field) ? code(value as number) : value],
  ))
  // Each entry in the field order the HID reads give.
  const ordered = (e: Record<string, number | boolean>): T =>
    Object.fromEntries(Object.keys(empty).map((k) => [k, e[k]])) as T
  return [ordered(first), ...Array.from({ length: 31 }, () => ordered(empty))]
}

export function virtualState(): KeyboardState {
  const flat = datasetNumbers('DEFAULT_KEYMAP')
  const keymap = new Map<string, number>()
  for (let l = 0; l < 4; l++) {
    for (let r = 0; r < 5; r++) {
      for (let c = 0; c < 14; c++) keymap.set(`${l},${r},${c}`, code(flat[(l * 5 + r) * 14 + c]))
    }
  }
  const head = datasetNumbers('DEFAULT_MACRO_BUFFER_HEAD')
  return {
    ...emptyState(),
    viaProtocol: 9,
    vialProtocol: PROTOCOL,
    uid: '0x004b504754524956',
    definition: DEFINITION,
    layers: 4,
    rows: 5,
    cols: 14,
    keymap,
    encoderCount: 0,
    layoutOptions: 0,
    macroCount: 16,
    macroBufferSize: 900,
    macroBuffer: [...head, ...new Array<number>(900 - head.length).fill(0)],
    tapDanceEntries: entries('SAMPLE_TAP_DANCE',
      { onTap: 0, onHold: 0, onDoubleTap: 0, onTapHold: 0, tappingTerm: 200 },
      ['onTap', 'onHold', 'onDoubleTap', 'onTapHold']),
    comboEntries: entries('SAMPLE_COMBO', { key1: 0, key2: 0, key3: 0, key4: 0, output: 0 },
      ['key1', 'key2', 'key3', 'key4', 'output']),
    keyOverrideEntries: entries('SAMPLE_KEY_OVERRIDE',
      { triggerKey: 0, replacementKey: 0, layers: 65535, triggerMods: 0, negativeMods: 0, suppressedMods: 0, options: 7, enabled: false },
      ['triggerKey', 'replacementKey']),
    altRepeatKeyEntries: entries('SAMPLE_ALT_REPEAT_KEY',
      { lastKey: 0, altKey: 0, allowedMods: 0, options: 0, enabled: false }, ['lastKey', 'altKey']),
    dynamicCounts: { tapDance: 32, combo: 32, keyOverride: 32, altRepeatKey: 32, featureFlags: 3 },
    supportedQsids: new Set(Object.keys(QMK_VALUES).map(Number)),
    qmkSettingsValues: QMK_VALUES,
    layerNames: ['', '', '', ''],
    unlockStatus: { unlocked: true, inProgress: false, keys: [] },
  }
}

export const KEY_NAMES = [
  'LT1(KC_SPACE)', 'LSFT_T(KC_A)', 'TD(3)', 'M3', 'USER00', 'USER04', 'MO(2)', 'LM1(MOD_LSFT)',
  'LCSG_T(KC_B)', 'LCSG(KC_C)', 'QK_BOOT', 'KC_TRNS', 'LSFT(KC_1)', 'DF(1)', 'TO(3)', '0x5fff', 'RGB_TOG',
  'SH_T(KC_A)', 'KC_MS_U', 'OSM(MOD_LSFT)', 'PDF(1)',
]

/** Macros with every action. */
export function richMacros(): MacroAction[][] {
  const k = (name: string): number => deserialize(name)
  const macros: MacroAction[][] = [
    [{ type: 'text', text: 'Hello, World!' }],
    [{ type: 'tap', keycodes: [k('KC_A'), k('KC_B')] }],
    [{ type: 'down', keycodes: [k('KC_LCTRL')] }, { type: 'tap', keycodes: [k('KC_C')] }, { type: 'up', keycodes: [k('KC_LCTRL')] }],
    [{ type: 'delay', delay: 500 }, { type: 'text', text: 'x' }, { type: 'delay', delay: 0 }, { type: 'delay', delay: 64000 }],
    [{ type: 'tap', keycodes: [k('LSFT(KC_A)'), k('MO(1)'), k('USER00'), k('M2'), 0x0100] }],
    [],
    [{ type: 'text', text: '~ !"#\\' }],
    [{ type: 'delay', delay: 70000 }, { type: 'tap', keycodes: [0] }, { type: 'text', text: '' }],
  ]
  while (macros.length < 16) macros.push([])
  return macros
}

function padded(bytes: number[]): number[] {
  return [...bytes, ...new Array<number>(Math.max(0, 900 - bytes.length)).fill(0)]
}

export function richState(): KeyboardState {
  const state = virtualState()
  const keymap = new Map(state.keymap)
  KEY_NAMES.forEach((name, i) => keymap.set(`1,${Math.floor(i / 14)},${i % 14}`, deserialize(name)))
  return {
    ...state,
    keymap,
    layoutOptions: 0x01020304,
    macroBuffer: padded(serializeAllMacros(richMacros(), PROTOCOL)),
    tapDanceEntries: [
      { onTap: deserialize('LSFT(KC_A)'), onHold: deserialize('MO(1)'), onDoubleTap: deserialize('TD(2)'), onTapHold: deserialize('M1'), tappingTerm: 65535 },
      ...state.tapDanceEntries.slice(1),
    ],
    keyOverrideEntries: [
      { triggerKey: deserialize('KC_B'), replacementKey: deserialize('LCTL(KC_V)'), layers: 5, triggerMods: 255, negativeMods: 1, suppressedMods: 2, options: 127, enabled: false },
      ...state.keyOverrideEntries.slice(1),
    ],
    altRepeatKeyEntries: [
      { lastKey: deserialize('USER01'), altKey: deserialize('KC_V'), allowedMods: 255, options: 7, enabled: true },
      ...state.altRepeatKeyEntries.slice(1),
    ],
    qmkSettingsValues: { ...QMK_VALUES, 21: [255, 255, 255, 255], 7: [1, 2] },
    layerNames: ['Base', '日本語レイヤー ✓ 😀', 'with "quotes" \\ back\n', 'lone \ud800'],
  }
}

/** The editor's saved macros, with text the buffer cannot hold. */
export function parsedState(): KeyboardState {
  const macros = richMacros()
  macros[0] = [{ type: 'text', text: 'こんにちは é' }]
  return { ...richState(), parsedMacros: macros }
}

/** A buffer without a terminating 0, with bytes above ASCII. */
export function fullState(): KeyboardState {
  const v2 = PROTOCOL >= 2
  const head = [
    0xe3, 0x81, 0x82, 0xc3, 0xa9, 0, ...(v2 ? [1, 1, 4, 1, 5, 0x41, 0x52, 1, 4, 201, 2] : [1, 4, 2, 5, 3, 5]), 0,
    ...(v2 ? [1, 5, 0x00, 0xff, 1, 8, 65, 1] : []), 0,
  ]
  return { ...virtualState(), macroBuffer: [...head, ...new Array<number>(900 - head.length).fill(0x61)] }
}

export function encoderState(): KeyboardState {
  const { layout, encoderCount } = parseDefinitionLayout(ENCODER_DEFINITION)
  const keymap = new Map<string, number>()
  const encoderLayout = new Map<string, number>()
  for (let l = 0; l < 2; l++) {
    for (let r = 0; r < 2; r++) {
      for (let c = 0; c < 3; c++) keymap.set(`${l},${r},${c}`, deserialize(KEY_NAMES[(l * 6 + r * 3 + c) % KEY_NAMES.length]))
    }
    for (let e = 0; e < encoderCount; e++) {
      encoderLayout.set(`${l},${e},0`, deserialize('KC_VOLU'))
      encoderLayout.set(`${l},${e},1`, l === 0 ? deserialize('MO(1)') : 0)
    }
  }
  return {
    ...virtualState(),
    definition: ENCODER_DEFINITION,
    layout,
    encoderCount,
    layers: 2,
    rows: 2,
    cols: 3,
    keymap,
    encoderLayout,
    layerNames: ['', 'Fn'],
    qmkSettingsValues: {},
    supportedQsids: new Set<number>(),
  }
}

/** The macros of a snapshot: the named ones, else those of its buffer. */
export function snapshotMacroCount(vil: VilFile): number {
  if (vil.macroJson) return vil.macroJson.length
  return vil.macros.length > 0 ? splitMacroBuffer(vil.macros, 128).length : 16
}

/** Connects what a snapshot is exported with: `layers` layers and the
 *  snapshot's own macros, tap dances and custom keycodes, at its protocol.
 *  Its keymap.c takes 32 layers, the most a keyboard has, and its `.vil` the
 *  snapshot's own. */
export function connectForSnapshot(vil: VilFile, fallbackDefinition: KeyboardDefinition | null, layers: number): void {
  const definition = vil.definition ?? fallbackDefinition
  recreateKeyboardKeycodes({
    vialProtocol: isKnownVialProtocol(vil.vialProtocol) ? vil.vialProtocol : PROTOCOL,
    layers,
    macroCount: snapshotMacroCount(vil),
    tapDanceCount: vil.tapDance.length,
    customKeycodes: definition?.customKeycodes ?? null,
    midi: definition?.vial?.midi ?? '',
    supportedFeatures: new Set(FEATURES),
  })
}
