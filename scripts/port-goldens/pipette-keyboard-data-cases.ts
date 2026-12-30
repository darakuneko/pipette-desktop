// SPDX-License-Identifier: GPL-2.0-or-later
// The macro, entry editor, protocol and vial-gui conversions, recorded with
// the keyboard of pipette-keyboard-data-keyboard.ts connected.

import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import {
  altRepeatKeyToJson, comboToJson, isValidKeycode, keyOverrideToJson, macroToJson,
  parseAltRepeatKey, parseCombo, parseKeyOverride, parseMacro,
} from '../../src/renderer/components/editors/json-entry-serializers'
import { normalizeMacros, parseMacroBuffer } from '../../src/renderer/components/editors/macro-editor-utils'
import { padMacroBuffer } from '../../src/renderer/hooks/pad-macro-buffer'
import { deserialize } from '../../src/shared/keycodes/keycodes'
import {
  deserializeAllMacros, deserializeMacro, isValidMacroText, jsonToMacroActions, macroActionsToJson,
  macroKeycodesFit, parseMacroInput, serializeAllMacros, serializeMacro, splitMacroBuffer, storableMacro,
  type MacroAction,
} from '../../src/shared/macro'
import { isVialGuiFile, vialGuiToVil, vilToVialGuiJson, type VilExportContext } from '../../src/shared/vil-compat'
import { withStoredMacros } from '../../src/shared/vil-macros'
import { vilForKeyboard } from '../../src/shared/vil-protocol'
import type { VilFile } from '../../src/shared/types/protocol'
import { attempt, ROOT } from './pipette-keyboard-data-common'
import { connect, PROTOCOL, richMacros, richState } from './pipette-keyboard-data-keyboard'

export function macroCases(): unknown {
  connect()
  const buffers: number[][] = [
    [], [0], [0, 0], [65], [65, 0, 66], [65, 0, 0, 0, 0], [1], [1, 1], [1, 1, 4], [1, 2, 4, 1, 2, 5], [1, 4, 1],
    [1, 4, 1, 1], [1, 4, 201, 2], [1, 4, 0, 0], [1, 5, 4, 0], [1, 5, 0x41, 0x52], [1, 6, 0x00, 0xff, 1, 6, 0x05, 0xff],
    [1, 7, 1, 2, 1, 7, 3, 4], [1, 9, 65], [1, 1, 4, 1, 1, 5, 1, 2, 6], [2, 4, 2, 5, 3, 6], [3, 4], [65, 2, 4, 66, 1, 4],
    [0xe3, 0x81, 0x82], [1, 4, 255, 255], [300, 393, 0, 65], [65, 1, 1, 4, 66, 0, 67],
  ]
  const protocols = [0, 1, 2, 6, 9]
  const k = (name: string): number => deserialize(name)
  const actionLists: MacroAction[][] = [
    ...richMacros(),
    [{ type: 'text', text: 'é' }, { type: 'text', text: '\n' }, { type: 'text', text: 'ok' }],
    [{ type: 'tap', keycodes: [0, 0x5200, 0xff01, 0x100, 0xffff, 255, 256] }],
    [{ type: 'down', keycodes: [] }, { type: 'up', keycodes: [0] }],
    [{ type: 'delay', delay: 254 }, { type: 'delay', delay: 255 }, { type: 'delay', delay: 65024 }, { type: 'delay', delay: 65025 }],
    [{ type: 'tap', keycodes: [k('RGB_TOG'), k('QK_BOOT')] }],
  ]
  const jsons = [
    '[]', '{}', 'null', 'x', '[[]]', '[1]', '[[1]]', '[["text","a"]]', '[["text","é"]]', '[["text"]]', '[["text",1]]',
    '[["text","a","b"]]', '[["tap"]]', '[["tap","KC_A","KC_B"]]', '[["tap",4]]', '[["tap","NOT_A_KEY"]]', '[["tap","M1"]]',
    '[["tap","M20"]]', '[["down","LSFT(KC_A)"],["up","0x1234"]]', '[["tap","0xff01"]]', '[["tap","0x100"]]', '[["delay",5]]',
    '[["delay",-1]]', '[["delay",1.5]]', '[["delay","5"]]', '[["delay",5,6]]', '[["delay",1e300]]', '[["delay",-0]]',
    '[["delay",1e400]]', '[["nope",1]]', '[[1,"a"]]', '[["tap","KC_A"],["text","\\n"]]', '[["tap","USER00","TD(1)","MO(3)"]]',
  ]
  const storedMacros: [number, VilFile['macros'], unknown[][] | null | undefined, number | undefined][] = []
  const C = [['text', 'C']]
  const add = (vialProtocol: number | undefined, macros: number[], macroJson: unknown[][] | null | undefined, fallback = 6): void => {
    storedMacros.push([fallback, macros, macroJson, vialProtocol])
  }
  add(6, [1, 1, 4, 1, 1, 0, 0, 0x43, 0], [[['tap', 'KC_A', 'KC_NO']], C])
  add(1, [1, 4, 1, 0, 0, 0x43, 0], [[['tap', 'KC_A', 'KC_NO']], C])
  add(1, [1, 0, 0, 0x43, 0], [[['tap', '0x5200']], C])
  add(6, [1, 4, 1, 256, 0, 0x43, 0], [[['delay', 65025]], C])
  add(6, [1, 5, 1, 0x77, 1, 1, 0, 0, 0x43, 0], [[['tap', 'M1', 'KC_NO']], C])
  add(undefined, [1, 4, 1, 0, 0, 0x43, 0], [[['tap', 'KC_A', 'KC_NO']], C], 1)
  add(6, [1, 1, 4, 1, 5, 1, 0x77, 0, 0x43, 0], [[['tap', 'KC_A', 'KC_NO']], C])
  add(6, [1, 5, 1, 0x77, 0, 0x43, 0], [[['tap', 'M1']], C])
  add(6, [1, 5, 1, 0x77, 0, 0x43, 0], [[['tap', 'M100']], C])
  add(6, [1, 1, 4, 1, 5, 1, 0x77, 0, 0x43, 0], [[['tap', 'KC_A', 'NOT_A_KEY']], C])
  add(6, [1, 1, 4, 0, 0x43, 0], [[['tap', 'KC_A']], [['nope']]])
  add(6, [0x43, 0], [[['tap', 'KC_A']], C])
  add(6, [1, 1, 4, 0, 0x43, 0], [[['tap', 'KC_A']], C])
  add(6, [1, 1, 4, 0, 0x43, 0, 0, 0x7a, 0], [[['tap', 'KC_A']], C])
  add(6, [1, 1, 0, 0], undefined)
  add(6, [], [[['tap', 'KC_NO']]])
  add(5, [1, 5, 0x10, 0x5c, 0], [[['tap', 'RGB_TOG']]])
  add(6, [1, 1, 4, 0], [])
  add(6, [1, 1, 4, 0], null)
  add(6, [1, 1, 4, 0], [[['tap', 4, 0]]])
  add(6, [1, 1, 4, 0], [[['tap', null]]])
  add(6, [1, 1, 4, 0], [5 as never])
  add(6, [1, 1, 4, 0], ['abc' as never])

  return {
    buffers: buffers.map((buffer) => ({
      buffer,
      split: [0, 1, 2, 16].map((n) => splitMacroBuffer(buffer, n)),
      protocols: protocols.map((p) => ({
        protocol: p,
        actions: deserializeMacro(buffer, p),
        json: macroActionsToJson(deserializeMacro(buffer, p)),
        all: deserializeAllMacros(buffer, p, 3),
        editor: parseMacroBuffer(buffer, p, 3),
      })),
      padded: [0, 1, 3, 8].map((n) => padMacroBuffer(buffer, n)),
    })),
    actions: actionLists.map((actions) => ({
      actions,
      json: macroActionsToJson(actions),
      protocols: protocols.map((p) => ({
        protocol: p,
        storable: storableMacro(actions, p),
        bytes: serializeMacro(actions, p),
        fit: macroKeycodesFit(actions, p),
      })),
    })),
    all: protocols.map((p) => ({ protocol: p, bytes: serializeAllMacros(richMacros(), p) })),
    editor: { macros: actionLists, json: macroToJson(actionLists), normalized: normalizeMacros(actionLists) },
    jsons: jsons.map((json) => ({
      json,
      actions: jsonToMacroActions(json),
      input1: parseMacroInput(json, 1),
      input6: parseMacroInput(json, 6),
      text: isValidMacroText(json),
    })),
    parseMacro: ['x', '{}', '[]', '[[],[]]', '[[["tap","KC_A"]],5]', '[[["tap","KC_A"]],[["delay",2]]]', '[[["tap","0x200"]],[]]']
      .map((json) => ({ json, v1: parseMacro(json, 2, tag, 1), v6: parseMacro(json, 2, tag, 6) })),
    stored: storedMacros.map(([fallback, macros, macroJson, vialProtocol]) => {
      const vil = JSON.parse(JSON.stringify({ vialProtocol, macros, macroJson })) as VilFile
      return { vil: JSON.stringify(vil), fallback, result: attempt(() => JSON.stringify(withStoredMacros(vil, fallback))) }
    }),
  }
}

/** Keeps the key and values of a translation. */
const tag = (key: string, opts?: Record<string, unknown>): string => `${key} ${JSON.stringify(opts ?? {})}`

export function entryCases(): unknown {
  connect()
  const state = richState()
  const names = ['KC_A', 'KC_NO', 'KC_TRNS', 'LSFT(KC_A)', 'LT1(KC_SPACE)', 'TD(3)', 'TD(40)', 'M1', 'M20', 'M200',
    'USER00', 'USER40', '0', '0x0', '0x1234', '0x10000', '1+2', 'nope', '', ' KC_A', 'START_COLOR_LAYER', 'PDF(1)', 'MOD_LSFT']
  const combo = (a: unknown): string => JSON.stringify([a, ['KC_A', 'KC_B', 'KC_NO', 'KC_NO', 'KC_C']])
  const ko = { triggerKey: 'KC_A', replacementKey: 'KC_B', layers: 65535, triggerMods: 0, negativeMods: 255, suppressedMods: 1, options: 127, enabled: true }
  const ark = { lastKey: 'KC_A', altKey: 'KC_B', allowedMods: 255, options: 7, enabled: false }
  const variants = (base: Record<string, unknown>): string[] => [
    'x', '{}', '[]', '[null]', '[[1]]', JSON.stringify([base]), JSON.stringify([base, base]),
    ...Object.keys(base).flatMap((key) => [undefined, -1, 1.5, 65536, 256, 128, 8, '1', 'nope', true].map(
      (value) => JSON.stringify([{ ...base, [key]: value }]),
    )),
  ]
  return {
    valid: names.map((name) => ({ name, valid: isValidKeycode(name) })),
    comboJson: comboToJson(state.comboEntries.slice(0, 3)),
    keyOverrideJson: keyOverrideToJson(state.keyOverrideEntries.slice(0, 3)),
    altRepeatKeyJson: altRepeatKeyToJson(state.altRepeatKeyEntries.slice(0, 3)),
    entries: {
      combo: state.comboEntries.slice(0, 3),
      keyOverride: state.keyOverrideEntries.slice(0, 3),
      altRepeatKey: state.altRepeatKeyEntries.slice(0, 3),
    },
    combos: ['x', '{}', '[]', combo(['KC_A', 'KC_B', 'KC_C', 'KC_D', 'KC_E']), combo(['KC_A']), combo(5),
      combo(['KC_A', 'KC_B', 'KC_C', 'KC_D', 1]), combo(['KC_A', 'nope', 1, 'KC_D', 'KC_E'])]
      .map((json) => ({ json, result: parseCombo(json, 2, tag) })),
    keyOverrides: variants(ko).map((json) => ({ json, result: parseKeyOverride(json, 1, tag) })),
    altRepeatKeys: variants(ark).map((json) => ({ json, result: parseAltRepeatKey(json, 1, tag) })),
  }
}

/** A file of `vialProtocol` whose codes are its names'. */
function sampleFile(vialProtocol: number | undefined): VilFile {
  return JSON.parse(JSON.stringify({
    uid: '0x1',
    vialProtocol,
    keymap: { '0,0,0': 0x5201, '0,0,1': 0x04, '0,0,2': 0x5fff, '0,0,3': 0x5c00, '0,0,4': 0x999c3 },
    encoderLayout: { '0,0,0': 0xf9, '0,1,0': -1 },
    macros: [1, 5, 0x01, 0x52, 0, 0x43, 0, 0, 0],
    macroJson: [[['tap', 'DF(1)']], [['text', 'C']]],
    layoutOptions: 3,
    tapDance: [{ onTap: 0x5201, onHold: 0x6104, onDoubleTap: 0, onTapHold: 0, tappingTerm: 0x5201 }],
    combo: [{ key1: 0xf0, key2: 0x04, key3: 0, key4: 0, output: 0x5c00 }],
    keyOverride: [{ triggerKey: 0xf0, replacementKey: 0x5201, layers: 0x5201, triggerMods: 1, negativeMods: 0, suppressedMods: 0, options: 7, enabled: true }],
    altRepeatKey: [{ lastKey: 0xf0, altKey: 0x5201, allowedMods: 0, options: 0, enabled: true }],
    qmkSettings: { 7: [200, 0] },
    extra: { kept: true },
  })) as VilFile
}

export function conversionCases(): unknown {
  connect()
  const files: VilFile[] = [
    sampleFile(5), sampleFile(6), sampleFile(4), sampleFile(undefined), sampleFile(-1), sampleFile(9),
    { ...sampleFile(5), macroJson: undefined }, { ...sampleFile(6), macroJson: undefined },
    { ...sampleFile(5), macros: [] }, { ...sampleFile(5), vialProtocol: '5' as never },
  ]
  return files.flatMap((file) => [-1, 4, 5, 6].map((to) => {
    const input = JSON.stringify(file)
    return { input, to, result: attempt(() => JSON.stringify(vilForKeyboard(JSON.parse(input) as VilFile, to))) }
  }))
}

export function vialGuiCases(): unknown {
  connect()
  const bento = readFileSync(join(ROOT, 'src/renderer/hooks/__tests__/fixtures/bento-max.vil'), 'utf8')
  const small = {
    version: 1,
    layout: [[['KC_A', -1, 'MO(1)', 'M3', 'nope', 7]]],
    encoder_layout: [[['KC_B', -1], ['KC_A'], [-1, 'KC_C']]],
    tap_dance: [['KC_A', 'KC_B', 'KC_C', 'KC_D', 150], ['KC_A']],
    combo: [['KC_A', 'KC_B', 'KC_C', 'KC_D', 'KC_E'], []],
    key_override: [{ trigger: 'KC_A', replacement: 'KC_B', options: 135 }, { options: null, layers: null }, 5],
    alt_repeat_key: [{ keycode: 'KC_A', alt_keycode: 'KC_B', options: 15, allowed_mods: 3 }, {}],
    settings: { 7: 5000, 21: 4294967295, 2: 0, 1: -1, 5: 1.5, 6: '300', 9: 2147483648, x: 3 },
  }
  const uid = '"uid" :  18147293849398344426, '
  const variants: unknown[] = [
    small, { version: 1, layout: [] }, { version: 1, layout: [[[]]], layout_options: null, tap_dance: 0, settings: 0 },
    { version: 1, layout: [1, 'ab'] }, { version: 1, layout: [null] }, { version: 1, layout: [[null]] },
    { version: 1, layout: [], encoder_layout: [[null]] }, { version: 1, layout: [], encoder_layout: [[5]] },
    { version: 1, layout: [], tap_dance: {} }, { version: 1, layout: [], tap_dance: [null] },
    { version: 1, layout: [], combo: [5] }, { version: 1, layout: [], key_override: [null] },
    { version: 1, layout: [], settings: 'ab' },
  ]
  const imports = [bento, ...variants.map((v) => JSON.stringify(v).replace('{', `{${uid}`)), JSON.stringify(small)]
    .map((raw) => ({
      raw,
      isVialGui: isVialGuiFile(JSON.parse(raw)),
      result: attempt(() => JSON.stringify(vialGuiToVil(JSON.parse(raw) as Record<string, unknown>, raw, [1, 2, 0]))),
    }))
  const context: VilExportContext = {
    rows: 1, cols: 6, layers: 2, encoderCount: 2, vialProtocol: PROTOCOL, viaProtocol: 9, macroActions: [[['text', 'a']], []],
  }
  const base = sampleFile(PROTOCOL)
  const exports: VilFile[] = [
    base,
    { ...base, uid: '0xFFFFFFFFFFFFFFFF', qmkSettings: { 2: [50], 21: [255, 255, 255, 255, 9], 6: [0x88, 0x13] } },
    { ...base, uid: '', tapDance: [], combo: [], keyOverride: [], altRepeatKey: [], qmkSettings: {} },
    { ...base, uid: '12345678901234567890123', tapDance: [{ onTap: 4, onHold: 5, onDoubleTap: 6, onTapHold: 7 } as never] },
    { ...base, uid: 'nope' },
    { ...base, keyOverride: [{ triggerKey: 4, replacementKey: 5, options: 135, enabled: false } as never] },
    { ...base, combo: [null as never] },
  ]
  return {
    imports,
    exports: exports.map((vil) => ({
      vil: JSON.stringify(vil),
      context,
      result: attempt(() => vilToVialGuiJson(vil, context)),
    })),
  }
}
