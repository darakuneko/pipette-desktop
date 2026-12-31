// SPDX-License-Identifier: GPL-2.0-or-later
// Records the goldens of the pipette-ui PDF exports: the content stream of
// each page the shipped app's jsPDF code writes for saved layouts and for the
// layout options of a definition, and the metrics of jsPDF's Helvetica.
// Run from the repository root:
//   npx tsx scripts/port-goldens/pipette-ui-pdf.ts

import { writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { jsPDF } from 'jspdf'

// The footer takes the time of the export.
const RealDate = Date
class FixedDate extends RealDate {
  constructor(...args: unknown[]) {
    if (args.length === 0) super(2026, 0, 2, 3, 4)
    else super(...(args as [number, number]))
  }
}
globalThis.Date = FixedDate as DateConstructor

const { generateKeymapPdf } = await import('../../src/shared/pdf-export')
const { generateAllLayoutOptionsPdf, generateCurrentLayoutPdf } = await import('../../src/shared/pdf-layout-export')
const { buildSnapshotExportParams } = await import('../../src/renderer/export/snapshot-export-params')
const K = await import('../../src/shared/keycodes/keycodes')
const { parseDefinitionLayout } = await import('../../src/shared/kle/definition-layout')
const { parseLayoutLabels } = await import('../../src/shared/layout-options')
const { decodeLayoutOptions } = await import('../../src/shared/kle/layout-options')
const { deriveLayerCount } = await import('../../src/shared/vil-file')
import type { VilFile, KeyboardDefinition } from '../../src/shared/types/protocol'

const ROOT = resolve(fileURLToPath(import.meta.url), '../../..')
const CRATE = join(ROOT, 'src-tauri/crates/pipette-ui')
const PROTOCOL = 6

/** A matrix key's label with its layout option. */
const option = (key: string, index: number, choice: number): string => `${key}\n\n\n${index},${choice}`
/** An encoder's label. */
const encoder = (index: number, direction: number): string => `${index},${direction}\n\n\n\n\n\n\n\n\ne`

const KEYMAP = [
  ['0,0', '0,1', '0,2', { x: 0.5, w: 2 }, option('0,3', 0, 0), option('0,3', 0, 1), option('0,4', 0, 1)],
  [{ w: 1.5 }, '1,0', '1,1', { x: 0.25, w: 1.25, h: 2, w2: 1.5, h2: 1, x2: -0.25 }, '1,2'],
  [{ w: 1.25, w2: 1.75, l: true }, '2,0', '2,1', { d: true }, '2,2'],
  [{ w: 1.25 }, option('3,0', 1, 0), { w: 1.25 }, option('3,1', 1, 0), { w: 1.25 }, option('3,2', 1, 0)],
  [{ y: -1, w: 1.5 }, option('3,0', 1, 1), { x: 0.75, w: 1.5 }, option('3,2', 1, 1)],
  [{ r: 15, rx: 7, ry: 2 }, '3,3', '3,4'],
  [{ r: -30, rx: 9, ry: 4, x: 0.25 }, { h: 1.5 }, '2,3'],
  [{ r: 0, rx: 0, ry: 0, y: 5 }, encoder(0, 0), encoder(0, 1), '2,4'],
]

const DEFINITION = {
  name: 'PDF Board',
  matrix: { rows: 4, cols: 5 },
  customKeycodes: [
    { name: 'CUSTOM_A', title: 'first', shortName: 'Cust\n1' },
    { name: 'CUSTOM_B', title: 'second', shortName: 'かな' },
  ],
  layouts: { labels: ['Split Backspace', ['Bottom Row', 'ANSI', 'WKL']], keymap: KEYMAP },
} as unknown as KeyboardDefinition

const NO_KEYS = { name: 'Empty', matrix: { rows: 1, cols: 1 }, layouts: { keymap: [] } } as unknown as KeyboardDefinition

function connect(definition: KeyboardDefinition, layers: number, tapDanceCount: number): void {
  K.recreateKeyboardKeycodes({
    vialProtocol: PROTOCOL,
    layers,
    macroCount: 16,
    tapDanceCount,
    customKeycodes: definition.customKeycodes ?? null,
    midi: '',
    supportedFeatures: new Set(['caps_word', 'layer_lock', 'persistent_default_layer', 'repeat_key']),
  })
}

/** The codes of layer 0, the first key of each row first. */
const LAYER_0 = [
  'KC_ESCAPE', 'KC_1', 'LSFT_T(KC_A)', 'KC_BSPACE', 'KC_GRAVE',
  'LT1(KC_SPACE)', 'LSFT(KC_2)', 'KC_ENTER', 'KC_NO', 'KC_TRNS',
  'MO(1)', 'CUSTOM00', 'CUSTOM01', 'TD(0)', 'M1',
  'KC_LCTRL', 'KC_LGUI', 'KC_LALT', 'RCTL_T(KC_BSLASH)', 'LT2(KC_NONUS_BSLASH)',
]
const LAYER_1 = [
  'KC_F1', 'KC_F2', 'KC_AUDIO_VOL_UP', 'KC_PSCREEN', 'RGB_TOG',
  'MT(MOD_LCTL|MOD_LSFT,KC_C)', 'OSM(MOD_LSFT)', 'OSL(2)', 'TG(3)', 'QK_BOOT',
  'KC_KP_PLUS', 'KC_MS_U', 'KC_WWW_SEARCH', 'BL_TOGG', 'MAGIC_TOGGLE_NKRO',
  'ALL_T(KC_Z)', 'LCTL(KC_LEFT)', 'DF(1)', 'TO(0)', 'KC_APPLICATION',
]

function keymapOf(layers: string[][]): Record<string, number> {
  const out: Record<string, number> = {}
  layers.forEach((names, layer) => {
    names.forEach((name, i) => {
      out[`${layer},${Math.floor(i / 5)},${i % 5}`] = K.deserialize(name)
    })
  })
  return out
}

const code = (name: string): number => K.deserialize(name)

/** The bytes of macros: text, taps, holds and delays of protocol 6. */
function macroBytes(): number[] {
  const text = (s: string): number[] => Array.from(Buffer.from(s, 'utf8'))
  const tap = (kc: number): number[] => [1, 1, kc]
  const down = (kc: number): number[] => [1, 2, kc]
  const up = (kc: number): number[] => [1, 3, kc]
  const delay = (ms: number): number[] => [1, 4, (ms % 255) + 1, Math.floor(ms / 255) + 1]
  const macros = [
    [...text('hello (world) \\ é かな'), ...tap(4), ...delay(100)],
    [...down(225), ...tap(4), ...tap(5), ...up(225), ...delay(1500)],
    [],
    // More than a card holds, with an action after it.
    [...Array.from({ length: 40 }, (_, i) => tap(4 + (i % 26))).flat(), ...delay(10)],
    [...text('a long text that runs past the right edge of its card and keeps going'), ...tap(40)],
  ]
  return macros.flatMap((m) => [...m, 0])
}

function fullVil(definition: KeyboardDefinition, layoutOptions: number): VilFile {
  connect(definition, 32, 16)
  return {
    version: 2,
    uid: '0x1122334455667788',
    keymap: definition === NO_KEYS ? {} : keymapOf([LAYER_0, LAYER_1]),
    encoderLayout:
      definition === NO_KEYS
        ? {}
        : { '0,0,0': code('KC_AUDIO_VOL_UP'), '0,0,1': code('KC_AUDIO_VOL_DOWN'), '1,0,0': code('LT1(KC_A)'), '1,0,1': code('CUSTOM01') },
    macros: macroBytes(),
    layoutOptions,
    tapDance: Array.from({ length: 12 }, (_, i) =>
      i === 3
        ? { onTap: 0, onHold: 0, onDoubleTap: 0, onTapHold: 0, tappingTerm: 200 }
        : { onTap: code('KC_A') + i, onHold: i % 2 ? code('KC_LSHIFT') : 0, onDoubleTap: code('MO(1)'), onTapHold: 0, tappingTerm: 150 + i }),
    combo: Array.from({ length: 34 }, (_, i) =>
      i === 1
        ? { key1: 0, key2: 0, key3: 0, key4: 0, output: 0 }
        : { key1: code('KC_A'), key2: code('KC_B') + i, key3: i % 3 === 0 ? code('LT1(KC_A)') : 0, key4: 0, output: code('KC_ESCAPE') }),
    keyOverride: [
      { triggerKey: code('KC_1'), replacementKey: code('KC_2'), triggerMods: 0, negativeModMask: 0, suppressedMods: 0, layers: 0xffff, options: 0, enabled: true },
      { triggerKey: 0, replacementKey: 0, triggerMods: 2, negativeModMask: 0, suppressedMods: 0, layers: 0xffff, options: 0, enabled: true },
      { triggerKey: code('KC_3'), replacementKey: 0, triggerMods: 0xff, negativeModMask: 0, suppressedMods: 0, layers: 1, options: 0, enabled: false },
      { triggerKey: 0, replacementKey: code('KC_4'), triggerMods: 0x11, negativeModMask: 0, suppressedMods: 0, layers: 1, options: 0, enabled: true },
    ],
    altRepeatKey: [
      { lastKey: code('KC_A'), altKey: code('KC_B'), allowedMods: 0, options: 0, enabled: true },
      { lastKey: code('KC_C'), altKey: 0, allowedMods: 0x22, options: 0, enabled: false },
      { lastKey: 0, altKey: 0, allowedMods: 1, options: 0, enabled: true },
    ],
    qmkSettings: {},
    definition,
    vialProtocol: PROTOCOL,
    viaProtocol: 9,
  } as unknown as VilFile
}

interface FontTables {
  widths: Record<number | 'fof', number>
  kerning: Record<number, Record<number, number> | undefined> & { fof: number }
}

interface Page {
  width: number
  height: number
  content: string[]
}

/** The pages of a PDF jsPDF wrote, in order. */
function pagesOf(base64: string): Page[] {
  const pdf = Buffer.from(base64, 'base64').toString('latin1')
  const objects = new Map<string, string>()
  for (const m of pdf.matchAll(/(\d+) 0 obj\n([\s\S]*?)\nendobj/g)) objects.set(m[1], m[2])
  const kids = /\/Kids \[([^\]]*)\]/.exec(pdf)![1]
  return [...kids.matchAll(/(\d+) 0 R/g)].map(([, id]) => {
    const page = objects.get(id)!
    const [, width, height] = /\/MediaBox \[0 0 (\S+) (\S+)\]/.exec(page)!
    const contents = /\/Contents (\d+) 0 R/.exec(page)![1]
    const stream = /stream\n([\s\S]*)\nendstream/.exec(objects.get(contents)!)![1]
    return { width: Number(width), height: Number(height), content: stream.split('\n') }
  })
}

function keymapCase(name: string, deviceName: string, vil: VilFile) {
  // As the Data window: the keyboard's own keycodes.
  connect(vil.definition!, 32, vil.tapDance.length)
  const params = buildSnapshotExportParams(vil, { fallbackDefinition: null, macroCount: 16, vialProtocol: PROTOCOL })
  const base64 = generateKeymapPdf({
    ...params,
    deviceName,
    keycodeLabel: K.keycodeLabel,
    isMask: K.isMask,
    findOuterKeycode: K.findOuterKeycode,
    findInnerKeycode: K.findInnerKeycode,
  })
  return { name, deviceName, vil, pages: pagesOf(base64) }
}

function layoutCase(name: string, deviceName: string, definition: KeyboardDefinition, layoutOptions: number) {
  const labels = definition.layouts?.labels
  const input = {
    deviceName,
    keys: parseDefinitionLayout(definition).layout!.keys,
    layoutOptions: parseLayoutLabels(labels),
    currentValues: labels ? decodeLayoutOptions(layoutOptions, labels) : new Map<number, number>(),
  }
  return {
    name,
    deviceName,
    definition,
    layoutOptions,
    all: pagesOf(generateAllLayoutOptionsPdf(input)),
    current: pagesOf(generateCurrentLayoutPdf(input)),
  }
}

/** Many options, so that the header runs over lines and the variants over
 *  pages. */
const MANY_OPTIONS = {
  name: 'Tall',
  matrix: { rows: 8, cols: 3 },
  layouts: {
    labels: [
      ['A rather long option name', 'the first of its choices', 'the second of its choices', 'third'],
      ['Another long option name', 'one', 'two'],
      'A switch with a long name of its own',
    ],
    keymap: [
      [option('0,0', 0, 0), option('0,0', 0, 1), option('0,0', 0, 2)],
      ['1,0'],
      ['2,0'],
      ['3,0'],
      ['4,0'],
      ['5,0'],
      [option('6,0', 1, 0), option('6,0', 1, 1)],
      [option('7,0', 2, 1)],
    ],
  },
} as unknown as KeyboardDefinition

const PLAIN = { name: 'Plain', matrix: { rows: 1, cols: 2 }, layouts: { keymap: [['0,0', '0,1']] } } as unknown as KeyboardDefinition

const keymap = [
  keymapCase('options at their defaults', 'PDF Board', fullVil(DEFINITION, 0)),
  keymapCase('other options and a name outside Latin-1', 'キーボード (test)', fullVil(DEFINITION, 3)),
  keymapCase('no keys', '', fullVil(NO_KEYS, -1)),
]
const layout = [
  layoutCase('options at their defaults', 'PDF Board', DEFINITION, 0),
  layoutCase('other options', 'PDF Board', DEFINITION, 3),
  layoutCase('many options', 'Tall', MANY_OPTIONS, 0),
  layoutCase('no options', 'キーボード', PLAIN, -1),
]

writeFileSync(join(CRATE, 'tests/fixtures/pdf.json'), `${JSON.stringify({ keymap, layout })}\n`)

// The widths and kerning jsPDF measures Helvetica with, for U+0020..U+00FF.
const doc = new jsPDF()
const tables = ['normal', 'bold', 'italic'].map((style) => {
  doc.setFont('helvetica', style)
  // jsPDF's types leave the font's tables out.
  const internal = doc.internal as unknown as { getFont(): { metadata: { Unicode: FontTables } } }
  const { widths, kerning } = internal.getFont().metadata.Unicode
  const chars = Array.from({ length: 224 }, (_, i) => i + 32)
  const pairs: string[] = []
  for (const current of chars) {
    for (const previous of chars) {
      const shift = kerning[current]?.[previous]
      if (shift !== undefined) pairs.push(`(${current}, ${previous}, ${shift / kerning.fof})`)
    }
  }
  const measured = chars.map((c) => Math.round(((widths[c] || widths[0]) / widths.fof) * 100))
  return { name: style.toUpperCase(), measured, pairs }
})
const source = [
  '// SPDX-License-Identifier: GPL-2.0-or-later',
  '//! The widths and kerning of Helvetica in hundredths of the font size, for',
  '//! U+0020 to U+00FF, as jsPDF measures text with them. Written by',
  '//! scripts/port-goldens/pipette-ui-pdf.ts; not edited by hand.',
  '',
  '/// The metrics of one face.',
  'pub(super) struct Metrics {',
  '    pub(super) widths: [u8; 224],',
  '    /// `(character, the one before, shift in hundredths)`, sorted.',
  '    pub(super) kerning: &\'static [(u8, u8, i8)],',
  '}',
  ...tables.flatMap(({ name, measured, pairs }) => [
    '',
    '#[rustfmt::skip]',
    `pub(super) const ${name}: Metrics = Metrics {`,
    `    widths: [${measured.join(', ')}],`,
    `    kerning: &[${pairs.map((p) => p.replace(/(-?[\d.]+)\)$/, (_, v) => `${Math.round(Number(v) * 100)})`)).join(', ')}],`,
    '};',
  ]),
  '',
]
writeFileSync(join(CRATE, 'src/pdf/metrics.rs'), source.join('\n'))
console.log('keymap pages', keymap.map((c) => c.pages.length), 'layout pages', layout.map((c) => [c.all.length, c.current.length]))
