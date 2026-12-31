// SPDX-License-Identifier: GPL-2.0-or-later
// Records what the TypeScript protocol, load and probe code sends and returns,
// for the tests of src-tauri/crates/pipette-vial. Also writes the constant and
// setting width tables of that crate. Usage: npx tsx scripts/port-goldens/pipette-vial.ts
//
// The real modules run unchanged; only the Tauri `invoke` under
// src/tauri-shim/hid-transport.ts is replaced by a scripted keyboard.

import { execFileSync } from 'node:child_process'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { createElement } from 'react'
import { renderToString } from 'react-dom/server'
import * as protocol from '../../src/tauri-shim/protocol'
import { createProtocolMembers } from '../../src/tauri-shim/protocol-members'
import { runProbeSequence } from '../../src/shared/hid/probe-sequence'
import * as constants from '../../src/shared/constants/protocol'
import { normalizeQmkSettingData } from '../../src/shared/qmk-settings-normalize'
import settingsDefs from '../../src/shared/qmk-settings-defs.json'
import { parseDefinitionLayout } from '../../src/shared/kle/definition-layout'
import type { KeyboardDefinition } from '../../src/shared/types/protocol'
import { useKeyboardReload } from '../../src/renderer/hooks/useKeyboardReload'
import { useKeyboardLoaders } from '../../src/renderer/hooks/useKeyboardLoaders'
import { emptyState, type KeyboardState } from '../../src/renderer/hooks/keyboard-types'

const CRATE = resolve(import.meta.dirname, '../../src-tauri/crates/pipette-vial')
const FIXTURES = join(CRATE, 'tests/fixtures')

// --- Scripted device ---

interface Exchange {
  request: string
  response?: string
  error?: string
}

type Responder = (packet: number[]) => number[]

let responder: Responder = () => {
  throw new Error('no responder')
}
let exchanges: Exchange[] = []

const hex = (bytes: number[]): string => Buffer.from(bytes).toString('hex')

async function invoke(command: string, args: { data: number[] }): Promise<number[]> {
  if (command !== 'send_receive') throw new Error(`unexpected command ${command}`)
  const request = hex(args.data)
  try {
    const response = responder(args.data)
    exchanges.push({ request, response: hex(response) })
    return response
  } catch (err) {
    const message = (err as Error).message
    exchanges.push({ request, error: message })
    throw message
  }
}

const globals = globalThis as unknown as { window: Record<string, unknown> }
globals.window = { __TAURI_INTERNALS__: { invoke } }

function report(...bytes: number[]): number[] {
  const out = new Array<number>(32).fill(0)
  bytes.forEach((b, i) => {
    out[i] = b & 0xff
  })
  return out
}

function write(path: string, value: unknown): void {
  writeFileSync(path, `${JSON.stringify(value, null, 1)}\n`)
}

// --- Constant tables ---

function writeConstants(): void {
  const lines = [
    '// SPDX-License-Identifier: GPL-2.0-or-later',
    '// Recorded values of src/shared/constants/protocol.ts. Included by',
    '// src/constants.rs.',
    '',
  ]
  const add = (name: keyof typeof constants, type: string): void => {
    const value = constants[name]
    const literal = typeof value === 'string' ? JSON.stringify(value) : String(value)
    lines.push(`pub const ${name}: ${type} = ${literal};`)
  }
  add('ECHO_RETRY_COUNT', 'u32')
  add('ECHO_RETRY_DELAY_MS', 'u64')
  add('ECHO_DETECTED_MSG', '&str')
  add('EMPTY_UID', '&str')
  add('VIAL_PROTOCOL_ADVANCED_MACROS', 'u32')
  add('VIAL_PROTOCOL_MATRIX_TESTER', 'u32')
  add('VIAL_PROTOCOL_DYNAMIC', 'u32')
  add('VIAL_PROTOCOL_QMK_SETTINGS', 'u32')
  add('VIAL_PROTOCOL_EXT_MACROS', 'u32')
  add('VIAL_PROTOCOL_KEY_OVERRIDE', 'u32')
  add('QMK_BACKLIGHT_BRIGHTNESS', 'u8')
  add('QMK_BACKLIGHT_EFFECT', 'u8')
  add('QMK_RGBLIGHT_BRIGHTNESS', 'u8')
  add('QMK_RGBLIGHT_EFFECT', 'u8')
  add('QMK_RGBLIGHT_EFFECT_SPEED', 'u8')
  add('QMK_RGBLIGHT_COLOR', 'u8')
  writeFileSync(join(CRATE, 'data/constants.rs'), `${lines.join('\n')}\n`)
}

function knownQsids(): Map<number, number> {
  const widths = new Map<number, number>()
  for (const tab of settingsDefs.tabs as { fields: { qsid: number; width?: number }[] }[]) {
    for (const field of tab.fields) {
      if (!widths.has(field.qsid)) widths.set(field.qsid, field.width ?? 1)
    }
  }
  return widths
}

function writeQmkWidths(): void {
  const entries = [...knownQsids()].sort(([a], [b]) => a - b)
  writeFileSync(
    join(CRATE, 'data/qmk_setting_widths.rs'),
    [
      '// SPDX-License-Identifier: GPL-2.0-or-later',
      '// (qsid, width in bytes) of src/shared/qmk-settings-defs.json. Included by',
      '// src/qmk_settings.rs.',
      '',
      'const QMK_SETTING_WIDTHS: &[(u16, u8)] = &[',
      ...entries.map(([qsid, width]) => `    (${qsid}, ${width}),`),
      '];',
      '',
    ].join('\n'),
  )

  const data = Array.from({ length: 31 }, (_, i) => i + 1)
  const qsids = new Set([...Array.from({ length: 64 }, (_, i) => i), ...knownQsids().keys(), 0x0100, 0xffff])
  write(join(FIXTURES, 'qmk-normalize.json'), {
    data,
    cases: [...qsids].map((qsid) => ({ qsid, expected: normalizeQmkSettingData(qsid, data) })),
    short: [0, 1, 2].map((length) => ({
      qsid: 7,
      data: data.slice(0, length),
      expected: normalizeQmkSettingData(7, data.slice(0, length)),
    })),
  })
}

// --- Single commands ---

interface CommandCase {
  name: string
  fn: keyof typeof protocol
  args?: unknown[]
  /** One per expected report, in order. A string rejects the invoke. */
  responses?: (number[] | string)[]
}

const range = (length: number, from = 0): number[] => Array.from({ length }, (_, i) => (from + i) & 0xff)
const at = (offset: number, bytes: number[]): number[] => report(...new Array<number>(offset).fill(0), ...bytes)
const le16s = (values: number[]): number[] => values.flatMap((v) => [v & 0xff, v >> 8])
const allUnused = (unlocked: number, inProgress: number): number[] => [unlocked, inProgress, ...new Array<number>(30).fill(0xff)]

const tapDance = { onTap: 0x41, onHold: 0x42, onDoubleTap: 0x43, onTapHold: 0x44, tappingTerm: 200 }
const wideTapDance = { onTap: 0x1234, onHold: 0x5678, onDoubleTap: 0x9abc, onTapHold: 0xdef0, tappingTerm: 0xffff }
const combo = { key1: 4, key2: 5, key3: 6, key4: 0, output: 0x29 }
const keyOverride = {
  triggerKey: 0x41, replacementKey: 0x42, layers: 0x0f, triggerMods: 1, negativeMods: 2, suppressedMods: 4,
  options: 0x05, enabled: true,
}
const altRepeat = { lastKey: 4, altKey: 5, allowedMods: 0x0f, options: 0x03, enabled: true }

const COMMAND_CASES: CommandCase[] = [
  { name: 'protocol version', fn: 'getProtocolVersion', responses: [report(0x01, 0x09, 0x0a)] },
  { name: 'layer count', fn: 'getLayerCount', responses: [report(0x11, 4)] },
  { name: 'keymap chunk', fn: 'getKeymapBuffer', args: [0x0100, 10], responses: [at(4, range(10, 0xa0))] },
  { name: 'keymap chunk past the report', fn: 'getKeymapBuffer', args: [0xfffe, 40], responses: [range(32)] },
  { name: 'set keycode', fn: 'setKeycode', args: [2, 3, 4, 0x1234], responses: [report()] },
  { name: 'layout options', fn: 'getLayoutOptions', responses: [report(2, 2, 0xde, 0xad, 0xbe, 0xef)] },
  { name: 'set layout options', fn: 'setLayoutOptions', args: [0xcafebabe], responses: [report()] },
  { name: 'macro count', fn: 'getMacroCount', responses: [report(0x0c, 16)] },
  { name: 'macro buffer size', fn: 'getMacroBufferSize', responses: [report(0x0d, 2, 0)] },
  { name: 'macro buffer in three chunks', fn: 'getMacroBuffer', args: [60], responses: [at(4, range(28)), at(4, range(28, 28)), at(4, range(4, 56))] },
  { name: 'macro buffer with large offsets', fn: 'getMacroBuffer', args: [300], responses: range(11).map(() => report()) },
  { name: 'empty macro buffer', fn: 'getMacroBuffer', args: [0] },
  { name: 'write no macro', fn: 'setMacroBuffer', args: [[]] },
  { name: 'write macros in three chunks', fn: 'setMacroBuffer', args: [range(60)], responses: range(3).map(() => report()) },
  { name: 'write macros with large offsets', fn: 'setMacroBuffer', args: [range(300)], responses: range(11).map(() => report()) },
  { name: 'lighting value', fn: 'getLightingValue', args: [9], responses: [report(8, 9, 0x80, 0x40, 0x20)] },
  { name: 'set lighting value', fn: 'setLightingValue', args: [0x83, 0x10, 0x20], responses: [report()] },
  { name: 'set lighting value past the report', fn: 'setLightingValue', args: [0x83, ...range(40)], responses: [report()] },
  { name: 'save lighting', fn: 'saveLighting', responses: [report()] },
  { name: 'matrix state', fn: 'getMatrixState', responses: [report(2, 3, 0xff, 0, 0xab)] },
  { name: 'vialrgb info', fn: 'getVialRGBInfo', responses: [report(8, 0x40, 1, 2, 200)] },
  { name: 'vialrgb mode', fn: 'getVialRGBMode', responses: [report(8, 0x41, 0x34, 0x12, 5, 6, 7, 8)] },
  {
    name: 'vialrgb supported over pages',
    fn: 'getVialRGBSupported',
    responses: [at(2, le16s(range(15, 2))), at(2, le16s([...range(3, 17), ...new Array<number>(12).fill(0xffff)]))],
  },
  {
    name: 'vialrgb supported stalls',
    fn: 'getVialRGBSupported',
    responses: [at(2, le16s([9, 3, 9, 7])), at(2, le16s([9, 4]))],
  },
  { name: 'vialrgb supported all zero', fn: 'getVialRGBSupported', responses: [report()] },
  { name: 'set vialrgb mode', fn: 'setVialRGBMode', args: [0x1234, 1, 2, 3, 4], responses: [report()] },
  { name: 'keyboard id', fn: 'getKeyboardId', responses: [report(6, 0, 0, 0, 0x07, 0x30, 0xb0, 0xd3, 0xbf, 0x7b, 0x86, 0x0a)] },
  { name: 'keyboard id with high bits', fn: 'getKeyboardId', responses: [report(...new Array<number>(12).fill(0xff))] },
  { name: 'definition size', fn: 'getDefinitionSize', responses: [report(0x34, 0x12)] },
  { name: 'definition size with high bits', fn: 'getDefinitionSize', responses: [report(0xff, 0xff, 0xff, 0xff)] },
  { name: 'definition in three blocks', fn: 'getDefinitionRaw', args: [70], responses: [range(32), range(32, 32), report(...range(6, 64))] },
  { name: 'empty definition', fn: 'getDefinitionRaw', args: [0] },
  { name: 'definition over 256 blocks', fn: 'getDefinitionRaw', args: [8200], responses: range(257).map((block) => range(32, block)) },
  { name: 'encoder', fn: 'getEncoder', args: [1, 0], responses: [report(0, 0x41, 0, 0x42)] },
  { name: 'set encoder', fn: 'setEncoder', args: [2, 1, 0, 0x1234], responses: [report()] },
  { name: 'unlock status unlocked', fn: 'getUnlockStatus', responses: [[1, 0, 2, 3, 4, 5, ...new Array<number>(26).fill(0xff)]] },
  { name: 'unlock status in progress', fn: 'getUnlockStatus', responses: [allUnused(0, 1)] },
  // A keyboard without the command sends it back.
  { name: 'unlock status echoed', fn: 'getUnlockStatus', responses: [report(0xfe, 0x05)] },
  { name: 'unlock status half unused pair', fn: 'getUnlockStatus', responses: [[2, 2, 0xff, 1, 1, 0xff, ...range(26)]] },
  { name: 'unlock start', fn: 'unlockStart', responses: [report()] },
  { name: 'unlock poll', fn: 'unlockPoll', responses: [report(1, 0, 42)] },
  { name: 'lock', fn: 'lock', responses: [report()] },
  { name: 'entry counts', fn: 'getDynamicEntryCount', responses: [report(8, 4, 2, 1)] },
  { name: 'entry counts with feature flags', fn: 'getDynamicEntryCount', responses: [[3, 2, 1, 0, ...new Array<number>(27).fill(0), 3]] },
  { name: 'entry counts after an echo', fn: 'getDynamicEntryCount', responses: [report(0xfe, 0x0d), report(5, 3, 1, 0)] },
  { name: 'entry counts echoed', fn: 'getDynamicEntryCount', responses: range(3).map(() => report(0xfe, 0x0d)) },
  { name: 'entry counts resembling an echo', fn: 'getDynamicEntryCount', responses: [report(0xfe, 0x0d, 5, 2)] },
  { name: 'entry counts differing from an echo in the fourth byte', fn: 'getDynamicEntryCount', responses: [report(0xfe, 0x0d, 0, 1)] },
  { name: 'entry counts echoing the first four bytes only', fn: 'getDynamicEntryCount', responses: [report(0xfe, 0x0d, 0, 0, 9), report(5, 3, 1, 0)] },
  { name: 'tap dance', fn: 'getTapDance', args: [3], responses: [report(0, 0x41, 0, 0x42, 0, 0x43, 0, 0x44, 0, 0xc8)] },
  { name: 'tap dance error', fn: 'getTapDance', args: [5], responses: [report(1)] },
  { name: 'set tap dance', fn: 'setTapDance', args: [2, tapDance], responses: [report()] },
  { name: 'set wide tap dance', fn: 'setTapDance', args: [255, wideTapDance], responses: [report()] },
  { name: 'combo', fn: 'getCombo', args: [1], responses: [report(0, 4, 0, 5, 0, 6, 0, 0, 0, 0x29)] },
  { name: 'combo error', fn: 'getCombo', args: [7], responses: [report(1)] },
  { name: 'set combo', fn: 'setCombo', args: [0, combo], responses: [report()] },
  { name: 'key override', fn: 'getKeyOverride', args: [0], responses: [report(0, 0x41, 0, 0x42, 0, 0x0f, 0, 1, 2, 4, 0x85)] },
  { name: 'key override disabled', fn: 'getKeyOverride', args: [1], responses: [report(0, 0x10, 0, 0x20, 0, 0xff, 0, 0, 0, 0, 3)] },
  { name: 'key override error', fn: 'getKeyOverride', args: [2], responses: [report(1)] },
  { name: 'set key override', fn: 'setKeyOverride', args: [3, keyOverride], responses: [report()] },
  { name: 'set key override disabled', fn: 'setKeyOverride', args: [0, { ...keyOverride, options: 0xff, enabled: false }], responses: [report()] },
  { name: 'alt repeat key', fn: 'getAltRepeatKey', args: [4], responses: [report(0, 4, 0, 5, 0, 0x0f, 0x0b)] },
  { name: 'alt repeat key disabled', fn: 'getAltRepeatKey', args: [0], responses: [report(0, 0x10, 0, 0x20, 0, 0xff, 5)] },
  { name: 'alt repeat key error', fn: 'getAltRepeatKey', args: [9], responses: [report(2)] },
  { name: 'set alt repeat key', fn: 'setAltRepeatKey', args: [1, altRepeat], responses: [report()] },
  { name: 'set alt repeat key disabled', fn: 'setAltRepeatKey', args: [0, { ...altRepeat, options: 0xff, enabled: false }], responses: [report()] },
  { name: 'qmk query', fn: 'qmkSettingsQuery', args: [1], responses: [report(1, 0, 2, 0, 0xff, 0xff)] },
  { name: 'qmk query large start', fn: 'qmkSettingsQuery', args: [0x0301], responses: [report()] },
  { name: 'qmk query after an echo', fn: 'qmkSettingsQuery', args: [0], responses: [report(0xfe, 0x09), report(1, 0, 0xff, 0xff)] },
  { name: 'qmk query echoed', fn: 'qmkSettingsQuery', args: [0], responses: range(3).map(() => report(0xfe, 0x09)) },
  { name: 'qmk query resembling an echo', fn: 'qmkSettingsQuery', args: [1], responses: [report(0xfe, 0x09, 0xff, 0xff)] },
  { name: 'qmk get', fn: 'qmkSettingsGet', args: [0x0100], responses: [report(0, 0x42)] },
  { name: 'qmk get error', fn: 'qmkSettingsGet', args: [0x0100], responses: [report(1)] },
  { name: 'qmk set', fn: 'qmkSettingsSet', args: [0x0200, [0xaa, 0xbb, 0xcc]], responses: [report()] },
  { name: 'qmk set past the report', fn: 'qmkSettingsSet', args: [2, range(40, 1)], responses: [report()] },
  { name: 'qmk set error', fn: 'qmkSettingsSet', args: [0x0200, [0xaa]], responses: [report(0xff)] },
  { name: 'qmk reset', fn: 'qmkSettingsReset', responses: [report()] },
  { name: 'transport error', fn: 'getLayerCount', responses: ['HID read timeout'] },
  { name: 'transport error after an echo', fn: 'getDynamicEntryCount', responses: [report(0xfe, 0x0d), 'device gone'] },
]

function queue(responses: (number[] | string)[]): Responder {
  let next = 0
  return () => {
    const response = responses[next++]
    if (response === undefined) throw new Error('no response left')
    if (typeof response === 'string') throw new Error(response)
    return response
  }
}

async function recordCommands(): Promise<void> {
  const cases = []
  for (const c of COMMAND_CASES) {
    exchanges = []
    responder = queue(c.responses ?? [])
    const fn = protocol[c.fn] as (...args: unknown[]) => Promise<unknown>
    const entry: Record<string, unknown> = { name: c.name, fn: c.fn, args: c.args ?? [] }
    try {
      const value = await fn(...(c.args ?? []))
      entry.ok = value instanceof Set || value instanceof Uint8Array ? Array.from(value) : (value ?? null)
    } catch (err) {
      entry.error = (err as Error).message
    }
    if (exchanges.length !== (c.responses?.length ?? 0)) {
      throw new Error(`${c.name}: ${exchanges.length} reports for ${c.responses?.length ?? 0} responses`)
    }
    cases.push({ ...entry, exchanges })
  }
  write(join(FIXTURES, 'protocol.json'), cases)
}

// --- Scripted keyboard ---

type Fault = 'echo' | 'status' | { error: string }

interface Board {
  vialProtocol: number[]
  definition: number[]
  layers: number
  macroCount: number
  macroSize: number
  layoutOptions: number[]
  counts: [number, number, number, number]
  featureFlags: number
  qsids: number[]
  /** Answers every settings query, whatever its start. */
  qsidPage?: number[]
  effects: number[]
  vialrgbVersion: number
  maxBrightness: number
  brightness: number
  fault: (packet: number[]) => Fault | undefined
}

function keyboard(board: Board): Responder {
  return (pkt) => {
    const fault = board.fault(pkt)
    if (fault === 'echo') return [...pkt]
    if (fault === 'status') return report(1)
    if (fault) throw new Error(fault.error)
    const word = (offset: number): number => (pkt[offset] << 8) | pkt[offset + 1]
    const chunk = (byte: (i: number) => number): number[] => at(4, range(pkt[3]).map((_, i) => byte(word(1) + i)))
    switch (pkt[0]) {
      case 0x01:
        return report(1, 0, 9)
      case 0x02:
        return report(2, 2, ...board.layoutOptions)
      case 0x08:
        if (pkt[1] === 0x40) return report(8, 0x40, board.vialrgbVersion, 0, board.maxBrightness)
        if (pkt[1] === 0x41) return report(8, 0x41, 13, 1, 100, 20, 30, board.brightness)
        if (pkt[1] === 0x42) {
          const after = pkt[2] | (pkt[3] << 8)
          const page = board.effects.filter((e) => e > after).slice(0, 15)
          return [8, 0x42, ...le16s([...page, ...new Array<number>(15 - page.length).fill(0xffff)])]
        }
        return report(8, pkt[1], (pkt[1] + 1) & 0xff, (pkt[1] + 2) & 0xff)
      case 0x0c:
        return report(0x0c, board.macroCount)
      case 0x0d:
        return report(0x0d, board.macroSize >> 8, board.macroSize)
      case 0x0e:
        return chunk((offset) => (offset * 7 + 1) & 0xff)
      case 0x11:
        return report(0x11, board.layers)
      case 0x12:
        return chunk((offset) => (offset % 2 === 0 ? offset >> 9 : offset >> 1) & 0xff)
      case 0xfe:
        break
      default:
        throw new Error(`unknown command ${pkt[0]}`)
    }
    switch (pkt[1]) {
      case 0x00:
        return report(...board.vialProtocol, 1, 2, 3, 4, 5, 6, 7, 8)
      case 0x01: {
        const size = board.definition.length
        return report(size & 0xff, (size >> 8) & 0xff, (size >> 16) & 0xff, size >>> 24)
      }
      case 0x02: {
        const start = pkt[2] * 32 + pkt[3] * 32 * 256
        return report(...board.definition.slice(start, start + 32))
      }
      case 0x03:
        return report(pkt[2] + 1, pkt[3] + 1, pkt[2] + 2, pkt[3] + 2)
      case 0x05:
        return [0, 0, 0, 0, 0, 1, ...new Array<number>(26).fill(0xff)]
      case 0x09: {
        if (board.qsidPage) return le16s(board.qsidPage)
        const after = pkt[2] | (pkt[3] << 8)
        const page = board.qsids.filter((q) => q > after || after === 0).slice(0, 16)
        return le16s([...page, ...new Array<number>(16 - page.length).fill(0xffff)])
      }
      case 0x0a:
        return [0, ...range(31, pkt[2])]
      case 0x0d: {
        if (pkt[2] === 0) {
          const out = report(...board.counts)
          out[31] = board.featureFlags
          return out
        }
        const seed = pkt[2] * 16 + pkt[3]
        const out = [0, ...range(31, seed)]
        // Sets the enabled bits of a key override and an alt repeat key.
        if (pkt[2] === 5) out[10] = 0x85
        if (pkt[2] === 7) out[6] = 0x0b
        return out
      }
      default:
        throw new Error(`unknown vial command ${pkt[1]}`)
    }
  }
}

// --- Definitions ---

/** A KLE legend whose fifth canonical label marks an encoder. */
const encoderKey = (index: number, direction: number): string => `${index},${direction}\n\n\n\n\n\n\n\n\ne`

function definitionJson(extra: Record<string, unknown> = {}, encoders: number[] = []): Record<string, unknown> {
  return {
    name: 'Golden',
    matrix: { rows: 3, cols: 5 },
    layouts: {
      keymap: [
        ['0,0', '0,1', '0,2', '0,3', '0,4'],
        encoders.flatMap((i) => [encoderKey(i, 0), encoderKey(i, 1)]),
      ],
    },
    ...extra,
  }
}

function compress(text: string, format = 'lzma'): number[] {
  return Array.from(execFileSync('xz', [`--format=${format}`, '-c'], { input: text }))
}

function decompress(bytes: number[]): string | null {
  try {
    return execFileSync('xz', ['-dc'], { input: Buffer.from(bytes), stdio: ['pipe', 'pipe', 'ignore'] }).toString()
  } catch {
    return null
  }
}

const compressedDefinition = (extra?: Record<string, unknown>, encoders?: number[]): number[] =>
  compress(JSON.stringify(definitionJson(extra, encoders)))

/** The definition text with a member JSON.stringify cannot write. */
const definitionWith = (member: string): number[] =>
  compress(JSON.stringify(definitionJson()).replace('{', `{${member},`))

/** Four layers of it are a keymap of 1600 bytes. */
const largeDefinition = (): number[] => compressedDefinition({ matrix: { rows: 10, cols: 20 } }, [0, 1, 2, 3])

function board(overrides: Partial<Board> = {}): Board {
  return {
    vialProtocol: [6, 0, 0, 0],
    definition: compressedDefinition({ lighting: 'vialrgb' }),
    layers: 2,
    macroCount: 16,
    macroSize: 70,
    layoutOptions: [0, 0, 0, 5],
    counts: [2, 2, 1, 1],
    featureFlags: 3,
    qsids: [1, 2, 7, 18, 21],
    effects: range(20, 2),
    vialrgbVersion: 1,
    maxBrightness: 200,
    brightness: 250,
    fault: () => undefined,
    ...overrides,
  }
}

const is = (...prefix: number[]) => (pkt: number[]): boolean => prefix.every((b, i) => pkt[i] === b)
function fail(match: (pkt: number[]) => boolean, fault: Fault = { error: 'HID read timeout' }): Board['fault'] {
  return (pkt) => (match(pkt) ? fault : undefined)
}

const RELOAD_CASES: [string, Board][] = [
  ['vialrgb with sparse encoders', board({ definition: compressedDefinition({ lighting: 'vialrgb' }, [2, 0]) })],
  ['qmk backlight and rgblight on protocol 5', board({ vialProtocol: [5, 0, 0, 0], definition: compressedDefinition({ lighting: 'qmk_backlight_rgblight' }, [0]) })],
  ['qmk rgblight on protocol 4', board({ vialProtocol: [4, 0, 0, 0], definition: compressedDefinition({ lighting: 'qmk_rgblight' }) })],
  ['qmk backlight on protocol 3', board({ vialProtocol: [3, 0, 0, 0], definition: compressedDefinition({ lighting: 'qmk_backlight' }) })],
  ['xz definition without lighting', board({ definition: compress(JSON.stringify(definitionJson()), 'xz') })],
  ['unsupported vialrgb version', board({ vialrgbVersion: 2 })],
  ['brightness below the maximum', board({ brightness: 100 })],
  ['no layers and no macro buffer', board({ layers: 0, macroSize: 0, counts: [0, 0, 0, 0], qsids: [] })],
  ['qsids over several pages', board({ qsids: range(20, 1) })],
  ['entry count echoed', board({ fault: fail(is(0xfe, 0x0d, 0), 'echo') })],
  ['lighting failed then settings echoed', board({ fault: (p) => (is(8, 0x41)(p) ? { error: 'HID read timeout' } : is(0xfe, 0x09)(p) ? 'echo' : undefined) })],
  ['entry count echoed then lighting and unlock failed', board({ fault: (p) => (is(0xfe, 0x0d, 0)(p) ? 'echo' : is(8, 0x40)(p) || is(0xfe, 0x05)(p) ? { error: 'gone' } : undefined) })],
  ['one rgblight value failed', board({ definition: compressedDefinition({ lighting: 'qmk_rgblight' }), fault: fail(is(8, 0x82)) })],
  ['vialrgb supported failed', board({ fault: fail(is(8, 0x42)) })],
  ['one setting value failed', board({ fault: fail(is(0xfe, 0x0a, 18), 'status') })],
  ['settings query failed', board({ fault: fail(is(0xfe, 0x09)) })],
  ['unlock status failed', board({ fault: fail(is(0xfe, 0x05)) })],
  ['protocol version failed', board({ fault: fail(is(1)) })],
  ['keyboard id failed', board({ fault: fail(is(0xfe, 0)) })],
  ['layer count failed', board({ fault: fail(is(0x11)) })],
  ['macro count failed', board({ fault: fail(is(0x0c)) })],
  ['macro size failed', board({ fault: fail(is(0x0d)) })],
  ['definition block failed', board({ fault: fail(is(0xfe, 2)) })],
  ['definition corrupt', board({ definition: range(40, 3) })],
  ['definition empty', board({ definition: [] })],
  ['definition not json', board({ definition: compress('{') })],
  ['definition null', board({ definition: compress('null') })],
  ['definition text empty', board({ definition: compress('') })],
  ['definition with a lone surrogate', board({ definition: definitionWith('"note":"\\ud83d"') })],
  ['definition with a number out of range', board({ definition: definitionWith('"note":1e999') })],
  ['definition nested 200 deep', board({ definition: definitionWith(`"note":${'['.repeat(200)}${']'.repeat(200)}`) })],
  ['qsid page that does not advance', board({ qsidPage: range(16).map((i) => (i % 2 === 0 ? 5 : 3)) })],
  ['qsids out of order', board({ qsidPage: [7, 2, 21, 1, 18, ...new Array<number>(11).fill(0xffff)] })],
  ['four encoders and a large keymap', board({ layers: 4, definition: largeDefinition() })],
  ['layout with a late rotation', board({ definition: compressedDefinition({ layouts: { keymap: [['0,0', { r: 15 }, '0,1']] } }) })],
  ['layout options failed', board({ fault: fail(is(2, 2)) })],
  ['keymap failed', board({ fault: fail(is(0x12)) })],
  ['encoder failed', board({ definition: compressedDefinition({}, [0]), fault: fail(is(0xfe, 3)) })],
  ['entry count failed', board({ fault: fail(is(0xfe, 0x0d, 0)) })],
  ['macro buffer failed', board({ fault: fail(is(0x0e)) })],
  ['combo refused', board({ fault: fail(is(0xfe, 0x0d, 3), 'status') })],
]

/** The hook's functions, taken from a server render. */
function renderHook<T>(hook: () => T): T {
  let result: T | undefined
  renderToString(
    createElement(() => {
      result = hook()
      return null
    }),
  )
  return result as T
}

function encoderIndicesOf(definition: KeyboardDefinition | null): number[] | string {
  if (!definition) return []
  try {
    return [...parseDefinitionLayout(definition).encoderIdx]
  } catch (err) {
    return (err as Error).message
  }
}

/** What the crate's caller-supplied layout parser answers for a definition. */
function geometryOf(compressed: number[]): unknown {
  const json = decompress(compressed)
  let definition: KeyboardDefinition | null
  try {
    definition = json ? (JSON.parse(json) as KeyboardDefinition) : null
  } catch {
    definition = null
  }
  if (!definition) return null
  const encoderIndices = encoderIndicesOf(definition)
  if (typeof encoderIndices === 'string') return { error: encoderIndices }
  return {
    rows: definition.matrix.rows,
    cols: definition.matrix.cols,
    encoderCount: parseDefinitionLayout(definition).encoderCount,
    encoderIndices,
  }
}

function serializeState(s: KeyboardState): Record<string, unknown> {
  const keymap: number[] = []
  for (let l = 0; l < s.layers; l++) {
    for (let r = 0; r < s.rows; r++) {
      for (let c = 0; c < s.cols; c++) keymap.push(s.keymap.get(`${l},${r},${c}`) as number)
    }
  }
  const encoders: number[][] = []
  for (let l = 0; l < s.layers; l++) {
    for (let i = 0; i < s.encoderCount; i++) {
      encoders.push([s.encoderLayout.get(`${l},${i},0`) as number, s.encoderLayout.get(`${l},${i},1`) as number])
    }
  }
  if (keymap.length !== s.keymap.size || encoders.length * 2 !== s.encoderLayout.size) {
    throw new Error('unexpected keymap keys')
  }
  return {
    isDummy: s.isDummy,
    viaProtocol: s.viaProtocol,
    vialProtocol: s.vialProtocol,
    uid: s.uid,
    layers: s.layers,
    rows: s.rows,
    cols: s.cols,
    encoderCount: s.encoderCount,
    layoutOptions: s.layoutOptions,
    keymap,
    encoders,
    macroCount: s.macroCount,
    macroBufferSize: s.macroBufferSize,
    macroBuffer: s.macroBuffer,
    dynamicCounts: s.dynamicCounts,
    tapDanceEntries: s.tapDanceEntries,
    comboEntries: s.comboEntries,
    keyOverrideEntries: s.keyOverrideEntries,
    altRepeatKeyEntries: s.altRepeatKeyEntries,
    supportedQsids: [...s.supportedQsids],
    qmkSettingsValues: s.qmkSettingsValues,
    unlockStatus: s.unlockStatusKnown ? s.unlockStatus : null,
    connectionWarning: s.connectionWarning,
    lighting: {
      backlightBrightness: s.backlightBrightness,
      backlightEffect: s.backlightEffect,
      rgblightBrightness: s.rgblightBrightness,
      rgblightEffect: s.rgblightEffect,
      rgblightEffectSpeed: s.rgblightEffectSpeed,
      rgblightHue: s.rgblightHue,
      rgblightSat: s.rgblightSat,
      vialrgbVersion: s.vialRGBVersion,
      vialrgbMaxBrightness: s.vialRGBMaxBrightness,
      vialrgbSupported: s.vialRGBSupported,
      vialrgbMode: s.vialRGBMode,
      vialrgbSpeed: s.vialRGBSpeed,
      vialrgbHue: s.vialRGBHue,
      vialrgbSat: s.vialRGBSat,
      vialrgbVal: s.vialRGBVal,
    },
  }
}

async function recordReloads(): Promise<void> {
  globals.window.vialAPI = {
    ...createProtocolMembers(protocol, async (compressed) => decompress(compressed)),
    pipetteSettingsGet: async () => null,
  }
  const cases = []
  for (const [name, spec] of RELOAD_CASES) {
    exchanges = []
    responder = keyboard(spec)
    let state = emptyState()
    const events: unknown[] = []
    let failedDuring: string | null = null
    console.error = (message: unknown) => {
      const match = /reload failed during (\S+):/.exec(String(message))
      if (match) failedDuring = match[1]
    }
    const { reload } = renderHook(() =>
      useKeyboardReload(
        (update) => {
          const next = typeof update === 'function' ? update(state) : update
          if (next.loadingProgress !== state.loadingProgress && next.loadingProgress !== '') {
            events.push({ phase: next.loadingProgress })
          } else if (next.uid !== state.uid && typeof update === 'function') {
            events.push({ uid: next.uid })
          }
          state = next
        },
        { qmkSettingsBaselineRef: { current: {} } },
        // No recorded keyboard is in an unlock sequence.
        () => {},
      ),
    )
    const result = await reload()
    cases.push({
      name,
      geometry: geometryOf(spec.definition),
      events,
      ...(result.ok
        ? { state: serializeState(state) }
        : { failure: { reason: result.reason, phase: failedDuring } }),
      exchanges,
    })
  }

  const dummies = []
  const layerCounts: unknown[] = [undefined, 1, 2.0, 2.5, 0, 32, 33, -1, '3', null]
  for (const layerCount of [...layerCounts, 'no dynamic_keymap']) {
    const definition = definitionJson(
      layerCount === 'no dynamic_keymap' ? {} : { dynamic_keymap: layerCount === undefined ? {} : { layer_count: layerCount } },
      [1],
    )
    let state = emptyState()
    const { loadDummy } = renderHook(() =>
      useKeyboardLoaders(
        (update) => {
          state = typeof update === 'function' ? update(state) : update
        },
        { qmkSettingsBaselineRef: { current: {} } } as never,
      ),
    )
    loadDummy(definition as unknown as KeyboardDefinition)
    dummies.push({
      definition: JSON.stringify(definition),
      geometry: geometryOf(compress(JSON.stringify(definition))),
      state: serializeState(state),
    })
  }
  write(join(FIXTURES, 'loader.json'), { reload: cases, dummy: dummies })
}

// --- Probe ---

async function recordProbes(): Promise<void> {
  const nameless = { ...definitionJson(), name: undefined }
  const probes: [string, Board][] = [
    ['sparse encoders', board({ definition: compressedDefinition({}, [2, 0]) })],
    ['signed protocol and layout options', board({ vialProtocol: [1, 2, 3, 0x80], layoutOptions: [0xff, 0xff, 0xff, 0xfe] })],
    ['no name and no encoders', board({ definition: compress(JSON.stringify(nameless)) })],
    ['no layers', board({ layers: 0, definition: compressedDefinition({}, [0]) })],
    ['definition corrupt', board({ definition: range(40, 3) })],
    ['definition empty', board({ definition: [] })],
    ['definition text empty', board({ definition: compress('') })],
    ['four encoders and a large keymap', board({ layers: 4, definition: largeDefinition() })],
    ['keymap read failed', board({ fault: fail(is(0x12)) })],
    ['keyboard id failed', board({ fault: fail(is(0xfe, 0)) })],
  ]
  const cases = []
  for (const [name, spec] of probes) {
    exchanges = []
    responder = keyboard(spec)
    const entry: Record<string, unknown> = { name, geometry: geometryOf(spec.definition) }
    try {
      const result = await runProbeSequence(
        (data) => invoke('send_receive', { data: report(...data) }).catch((message: string) => Promise.reject(new Error(message))),
        async (compressed) => decompress(compressed),
      )
      const keymap: number[] = []
      for (let l = 0; l < result.layers; l++) {
        for (let r = 0; r < result.rows; r++) {
          for (let c = 0; c < result.cols; c++) keymap.push(result.keymap[`${l},${r},${c}`])
        }
      }
      const encoders = Object.entries(result.encoderLayout).map(([key, keycode]) => [...key.split(',').map(Number), keycode])
      entry.result = { ...result, definition: undefined, keymap, encoderLayout: undefined, encoders }
    } catch (err) {
      entry.error = (err as Error).message
    }
    cases.push({ ...entry, exchanges })
  }
  write(join(FIXTURES, 'probe.json'), cases)
}

async function main(): Promise<void> {
  mkdirSync(FIXTURES, { recursive: true })
  mkdirSync(join(CRATE, 'data'), { recursive: true })
  console.warn = () => {}
  writeConstants()
  writeQmkWidths()
  await recordCommands()
  await recordReloads()
  await recordProbes()
}

void main().catch((err: unknown) => {
  process.stderr.write(`${String((err as Error).stack ?? err)}\n`)
  process.exit(1)
})
