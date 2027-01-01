// SPDX-License-Identifier: GPL-2.0-or-later
// Records the goldens of the pipette-layout crate from the TypeScript modules.
// Run from the repository root. Needs the `xz` command and a checkout of
// vial-qmk (GPL-2.0-or-later) next to the repository:
//   npx tsx scripts/port-goldens/pipette-layout.ts

import { ROOT, writeFixture, random } from './pipette-layout-common'
import { execFileSync } from 'node:child_process'
import { readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { parseKle } from '../../src/shared/kle/kle-parser'
import { parseDefinitionLayout } from '../../src/shared/kle/definition-layout'
import { filterVisibleKeys, repositionLayoutKeys } from '../../src/shared/kle/filter-keys'
import { decodeLayoutOptions } from '../../src/shared/kle/layout-options'
import { posKey, encoderPosKey } from '../../src/shared/kle/pos-key'
import { rotatePoint } from '../../src/shared/kle/rotate-point'
import {
  computeUnionPolygon,
  computeUnionPath,
  insetAxisAlignedPolygon,
  polygonToSvgPath,
} from '../../src/shared/kle/rect-union'
import {
  buildErgonomicsByPos,
  buildErgonomicsContext,
  detectSplitGap,
  estimateRowCategoryFromClusters,
  isPosKey,
} from '../../src/shared/kle/kle-ergonomics'
import {
  parseLayoutLabels,
  optionBits,
  packLayoutOptions,
  unpackLayoutOptions,
} from '../../src/shared/layout-options'
import type { KleKey } from '../../src/shared/kle/types'
import type { KeyboardDefinition } from '../../src/shared/types/protocol'
import { parseMatrixState } from '../../src/renderer/components/editors/matrix-utils'
import { recordGeometry } from './pipette-layout-widgets'

type Labels = (string | string[])[]

// ---------- Definitions ----------

/** Real keyboards, as paths in the vial-qmk checkout. */
const VIAL_QMK_DEFINITIONS = [
  // ISO and BAE enters as layout options.
  'keyboards/kiserdesigns/bigbae/keymaps/vial/vial.json',
  // A column-staggered split.
  'keyboards/cantor/keymaps/vial/vial.json',
  // A numpad with 2u keys.
  'keyboards/kbdfans/kbdpad/mk2/keymaps/vial/vial.json',
]

function definitionSources(): { name: string; json: string }[] {
  const virtual = execFileSync('xz', [
    '-dc',
    '--format=lzma',
    join(ROOT, 'src-tauri/crates/pipette-virtual-device/data/definition.lzma'),
  ]).toString('utf-8')
  const dir = join(ROOT, 'src-tauri/crates/pipette-ui/tests/fixtures/definitions')
  const fixtures = readdirSync(dir)
    .filter((f) => f.endsWith('.json'))
    .sort()
    .map((f) => ({ name: f, json: readFileSync(join(dir, f), 'utf-8') }))
  const real = VIAL_QMK_DEFINITIONS.map((path) => ({
    name: path,
    json: readFileSync(join(ROOT, '../vial-qmk', path), 'utf-8'),
  }))
  return [{ name: 'virtual-device', json: virtual }, ...fixtures, ...real]
}

const ODD_DEFINITIONS = [
  '{}',
  '[]',
  '{"matrix":{"rows":2,"cols":2},"layouts":{}}',
  '{"name":null,"matrix":{"rows":"2"},"layouts":{"keymap":null,"labels":null}}',
  '{"name":5,"lighting":7,"vial":{"midi":true},"dynamic_keymap":{"layer_count":"3"},"customKeycodes":{}}',
  '{"name":"x","layouts":{"keymap":0},"customKeycodes":[{},{"name":"A","shortName":null,"title":3}]}',
  '{"layouts":{"keymap":""}}',
  '{"layouts":{"keymap":"abc"}}',
  '{"layouts":{"keymap":7}}',
  '{"layouts":{"keymap":{"a":1}}}',
  '{"layouts":{"keymap":[]},"z":1,"2":"b","1":[1.5,1e21,-0,0.1],"vial":{"midi":"basic"},"dynamic_keymap":{"layer_count":8}}',
  '{"layouts":{"keymap":[["0,0"],{"name":"meta"},["1,0"]],"labels":["a",["b","x","y"],7,[1,2,3]]}}',
  '{"layouts":{"keymap":[["0,0",{"r":10},"0,1"]]}}',
]

function definitionFields(json: string): Record<string, unknown> {
  const def = JSON.parse(json) as KeyboardDefinition
  const text = (v: unknown): string | null => (v === undefined || v === null ? null : String(v))
  const num = (v: unknown): number | null => (typeof v === 'number' ? v : null)
  const str = (v: unknown): string | null => (typeof v === 'string' ? v : null)
  const custom = Array.isArray(def.customKeycodes)
    ? def.customKeycodes.map((c) => ({
        name: text(c.name),
        title: text(c.title),
        shortName: text(c.shortName),
      }))
    : null
  let layout: unknown
  try {
    const parsed = parseDefinitionLayout(def)
    layout = {
      keys: parsed.layout?.keys ?? null,
      encoderCount: parsed.encoderCount,
      encoderIdx: [...parsed.encoderIdx],
    }
  } catch (e) {
    layout = { error: e instanceof Error ? e.constructor.name : String(e) }
  }
  return {
    json,
    stringified: JSON.stringify(def),
    name: text(def.name),
    rows: num(def.matrix?.rows),
    cols: num(def.matrix?.cols),
    labelCount: Array.isArray(def.layouts?.labels) ? def.layouts.labels.length : null,
    lighting: str(def.lighting),
    custom,
    midi: str(def.vial?.midi),
    layerCount: num(def.dynamic_keymap?.layer_count),
    layout,
  }
}

// ---------- Layout options ----------

const MAX_COMBINATIONS = 128
const SAMPLED_COMBINATIONS = 64

/** Every combination of choices, or when there are more than
 *  MAX_COMBINATIONS: all zero, each single choice, all last and a sample. */
function combinations(labels: Labels): { all: boolean; values: number[][] } {
  const counts = labels.map((l) => (typeof l === 'string' ? 2 : Math.max(1, l.length - 1)))
  const total = counts.reduce((a, b) => a * b, 1)
  if (total <= MAX_COMBINATIONS) {
    let values: number[][] = [[]]
    for (const count of counts) {
      values = values.flatMap((v) => Array.from({ length: count }, (_, i) => [...v, i]))
    }
    return { all: true, values }
  }
  const zero = counts.map(() => 0)
  const values = [zero, counts.map((c) => c - 1)]
  counts.forEach((count, i) => {
    for (let choice = 1; choice < count; choice++) {
      values.push(zero.map((v, j) => (j === i ? choice : v)))
    }
  })
  const next = random(1)
  for (let n = 0; n < SAMPLED_COMBINATIONS; n++) {
    values.push(counts.map((c) => Math.floor(next() * c)))
  }
  return { all: false, values }
}

const entries = (map: Map<number, number>): [number, number][] =>
  [...map].sort((a, b) => a[0] - b[0])

function recordLayoutOptions(labelSets: unknown[]): unknown[] {
  const next = random(2)
  return labelSets.map((labels) => {
    const options = parseLayoutLabels(labels as Labels)
    const packedInputs = [
      -1, 0, 1, 2, 5, 6, 42, 255, 0x7fffffff, 0x80000000, 0xffffffff,
      ...Array.from({ length: 12 }, () => Math.floor(next() * 0x100000000)),
    ]
    return {
      labels,
      bits: options.map(optionBits),
      cases: packedInputs.map((packed) => {
        const unpacked = unpackLayoutOptions(packed, options)
        return {
          packed,
          decoded: entries(decodeLayoutOptions(packed, labels as Labels)),
          unpacked: entries(unpacked),
          repacked: packLayoutOptions(unpacked, options),
        }
      }),
      // Values wider than their field are cut to it.
      packedWide: packLayoutOptions(new Map(options.map((o) => [o.index, o.index + 5])), options),
    }
  })
}

// ---------- Recording ----------

function errorMessage(f: () => unknown): { ok: unknown } | { error: string } {
  try {
    return { ok: f() }
  } catch (e) {
    return { error: e instanceof Error ? e.message : String(e) }
  }
}

const encoder = (idx: number, dir: number): string => `${idx},${dir}${'\n'.repeat(9)}e`

const PARSER_INPUTS: unknown[] = [
  [['0,0']],
  [['0,0', '0,1', '0,2']],
  [['0,0', '0,1'], ['1,0', '1,1']],
  [],
  [[{ w: 2 }, '0,0']],
  [[{ x: 0.25 }, '0,0']],
  [[{ y: 0.5 }, '0,0']],
  [[{ w: 1.5 }, '0,0', '0,1']],
  [[{ x2: -0.25, w2: 1.5, h2: 2 }, '0,0']],
  [[{ w: 2.25, h: 1 }, '0,0']],
  [[{ r: 15, rx: 3, ry: 2 }, '0,0']],
  [[{ r: 10, rx: 2, ry: 1 }, '0,0', '0,1'], ['1,0']],
  [['0,0', { r: 10 }, '0,1']],
  [['0,0', { rx: null }]],
  [[{ rx: 5, ry: 3 }, '0,0']],
  [[{ c: '#ff0000' }, '0,0', '0,1']],
  [[{ d: true }, 'label']],
  [[{ n: true, l: true, d: true }, '0,0', '0,1']],
  [[{ g: true }, '0,0', { g: false }, '0,1'], ['1,0']],
  [[{ x2: 0.5, y2: 0.5 }, '0,0', '0,1']],
  [['3,7']],
  [['0,0\n\n\n1,2']],
  [[{ a: 0 }, '0,0\n\n\n1,3']],
  [['X']],
  [[encoder(0, 0), encoder(0, 1), encoder(2, 0), encoder(2, 1)]],
  [['2,1\n\n\n\n\n\n\n\n\ne']],
  [['0,0', '0,1'], [encoder(0, 0), encoder(0, 1)]],
  [[{ x: 0.25, w: 1.25, h: 2, w2: 1.5, h2: 1, x2: -0.25 }, '0,0']],
  [[{ c: '#333333' }, '0,0', { c: '#666666' }, '0,1']],
  [[{ x: 1 }, '0,0', { x: 0.5 }, '0,1']],
  [['a,b', '1,', ',2', '-1, 3', ' 4 ,5x', '1.9,2e3', '0x1,+7', '-0,-0', '1,2,3', '\u{feff}6,\u00a07']],
  [['0,0\n\n\na,1\n\ne', '1,1\n\n\n2,b']],
  [[{ a: '3' }, '0,0', { a: 7 }, '0,1\n\n\n1,1', { a: 9 }, '', { a: 9 }], ['']],
  [[{ a: 9 }, '0,0']],
  [[{ t: 5 }, '0,0']],
  [[{ t: '#111111\n#222222\n\n#000000', f: 5, f2: 4 }, 'a\nb\nc\nd', 'a\nb', { f: 3 }, 'a\nb']],
  [[{ fa: [1, 3, 0, '', null, 6] }, 'a\nb\nc\nd\ne\nf', { f2: 7 }, 'a\n\nc'], [{ a: 5, t: '\n#123456' }, 'x\ny']],
  [[{ a: 0 }, '0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12']],
  [[{ a: 2 }, '0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11']],
  [[{ w: 0, h: 0 }, '0,0', { w2: 0.5 }, '0,1']],
  [['0,0'], { name: 'meta' }, 'text', null, ['1,0', 5, null, true, ['x']]],
  [[{ n: 1, l: 'x', d: 0 }, '0,0']],
  [[{ r: -15, rx: 4, ry: 1, y: -1, x: -0.5, p: 'DSA', sm: 'x' }, '0,0'], [{ ry: 2 }, '1,0'], ['2,0']],
]

function recordParser(): unknown[] {
  return PARSER_INPUTS.map((rows) => ({
    input: JSON.stringify(rows),
    result: errorMessage(() => parseKle(rows as unknown[][]).keys),
  }))
}

function recordFilter(layouts: { name: string; keys: KleKey[]; labels: Labels }[]): unknown[] {
  return layouts.map(({ name, keys, labels }) => {
    const { all, values } = combinations(labels)
    const cases = values.map((choice) => {
      const options = new Map(choice.map((v, i) => [i, v]))
      const moved = repositionLayoutKeys(keys, options)
      const visible = filterVisibleKeys(moved, options)
      return {
        options: [...options],
        same: moved === keys,
        moved: moved.map((k) => [k.x, k.y, k.rotationX, k.rotationY]),
        visible: visible.map((k) => moved.indexOf(k)),
        filtered: filterVisibleKeys(keys, options).map((k) => keys.indexOf(k)),
      }
    })
    return { name, keys, all, cases }
  })
}

function makeKey(overrides: Partial<KleKey>): KleKey {
  return { ...parseKle([['0,0']]).keys[0], ...overrides }
}

/** The key sets of filter-keys.test.ts. */
const FILTER_SETS: { name: string; keys: Partial<KleKey>[]; labels: Labels }[] = [
  { name: 'decal', keys: [{ col: 0 }, { col: 1, decal: true }, { col: 2 }], labels: [] },
  {
    name: 'two options',
    keys: [
      { col: 0 },
      { col: 1, layoutIndex: 0, layoutOption: 0 },
      { col: 2, layoutIndex: 0, layoutOption: 1 },
      { col: 3, layoutIndex: 1, layoutOption: 0 },
      { col: 4, layoutIndex: 1, layoutOption: 1 },
    ],
    labels: ['a', 'b'],
  },
  {
    name: 'shift',
    keys: [
      { x: 0, y: 1, layoutIndex: 0, layoutOption: 0 },
      { x: 1, y: 1, col: 1, layoutIndex: 0, layoutOption: 0 },
      { x: 0, y: 5, row: 1, layoutIndex: 0, layoutOption: 1 },
      { x: 1, y: 5, row: 1, col: 1, layoutIndex: 0, layoutOption: 1 },
      { x: 5, y: 0, col: 5, layoutIndex: 1, layoutOption: 0 },
      { x: 5, y: 4, row: 1, col: 5, layoutIndex: 1, layoutOption: 1 },
      { x: 0, y: 0 },
    ],
    labels: ['a', 'b'],
  },
  {
    name: 'rotated 180',
    keys: [
      { x: 0, y: 1, layoutIndex: 0, layoutOption: 0 },
      { x: 0.5, y: 3, rotation: 180, rotationX: 0.5, rotationY: 3.5, row: 1, layoutIndex: 0, layoutOption: 1 },
    ],
    labels: ['a'],
  },
  {
    // Only the second rectangle reaches left of the main one, so it decides
    // how far the option moves.
    name: 'ISO enter alone in its option',
    keys: [
      { x: 12.75, y: 2, width: 2.25, width2: 2.25, layoutIndex: 0, layoutOption: 0 },
      { x: 16, y: 0, width: 1.25, height: 2, x2: -0.25, width2: 1.5, height2: 1, col: 1, layoutIndex: 0, layoutOption: 1 },
    ],
    labels: ['a'],
  },
  {
    name: 'no option 0, rotated ISO, NaN labels',
    keys: [
      { x: 2, y: 2, layoutIndex: 0, layoutOption: 1 },
      { x: 3, y: 0, layoutIndex: 1, layoutOption: 0 },
      { x: 3.25, y: 4, width: 1.25, height: 2, x2: -0.25, width2: 1.5, height2: 1, rotation: 23.5, rotationX: 4, rotationY: 4, layoutIndex: 1, layoutOption: 1 },
      { x: 7, layoutIndex: NaN, layoutOption: 0 },
      { x: 8, layoutIndex: NaN, layoutOption: NaN },
      { x: 9, layoutIndex: 1, layoutOption: NaN },
      { x: 10, layoutIndex: 1, layoutOption: 1, decal: true },
    ],
    labels: ['a', 'b'],
  },
]

function recordRectUnion(): unknown {
  const s = 54
  const spacing = (54 * 0.2) / (3.2 + 0.2)
  const rects: number[][] = [
    [0, 0, 1, 1, 5, 5, 1, 1],
    [0, 0, 1, 1, 1, 0, 1, 1],
    [0, 0, 4, 4, 1, 1, 2, 2],
    [0, 0, 2, 3, 0, 0, 3, 1],
    [10, 0, 60, 100, -5, 0, 75, 50],
    [0, 0, 2, 2, 0, 0, 2, 2],
    [0, 0, s * 1.5 - spacing, s * 2 - spacing, s * -0.75, s, s * 2.25 - spacing, s - spacing],
    [0, 0, 10, 30, 0, 10, 15, 20 + 1e-14],
    [0, 0, 10, 20, 0, 0, 15, 10.5],
    [0, 0, 20, 30, 0, 0, 30, 10],
    [0, 0, 30, 10, 10, -10, 10, 30],
    [0, 0, 10, 10, 5, 5, 10, 10],
  ]
  const next = random(3)
  const coordinate = (): number => Math.floor(next() * 9) * 6.75 - 13.5
  for (let i = 0; i < 300; i++) {
    const size = (): number => coordinate() + 27
    rects.push([coordinate(), coordinate(), size(), size(), coordinate(), coordinate(), size(), size()])
  }
  const unions = rects.map((r) => {
    const [ax, ay, aw, ah, bx, by, bw, bh] = r
    const polygon = computeUnionPolygon(ax, ay, aw, ah, bx, by, bw, bh)
    return {
      rects: r,
      polygon,
      inset: insetAxisAlignedPolygon(polygon, 1.5),
      path: computeUnionPath(ax, ay, aw, ah, bx, by, bw, bh, 4.32),
      insetPath: computeUnionPath(ax, ay, aw, ah, bx, by, bw, bh, 4.32, 1.588),
    }
  })
  // The cases of polygonToSvgPath in rect-union.test.ts, and a radius larger
  // than the sides allow.
  const square: [number, number][] = [[0, 0], [10, 0], [10, 10], [0, 10]]
  const lShape: [number, number][] = [[0, 0], [30, 0], [30, 10], [20, 10], [20, 30], [0, 30]]
  const cases: [[number, number][], number][] = [
    [[], 5],
    [[[0, 0], [1, 1]], 5],
    [square, 0],
    [square, 2],
    [square, 20],
    [lShape, 2],
  ]
  const polygons = cases.map(([vertices, r]) => ({ vertices, r, path: polygonToSvgPath(vertices, r) }))
  return { unions, polygons }
}

function recordRotation(): unknown[] {
  const next = random(4)
  const angles = Array.from({ length: 721 }, (_, i) => i - 360)
  for (let i = 0; i < 1500; i++) angles.push(next() * 720 - 360)
  angles.push(1e6, -0, 22.5, 7.5)
  return angles.map((angle) => {
    const px = next() * 1000 - 500
    const py = next() * 1000 - 500
    const cx = next() * 1000 - 500
    const cy = next() * 1000 - 500
    return [px, py, angle, cx, cy, ...rotatePoint(px, py, angle, cx, cy)]
  })
}

function recordErgonomics(layouts: { name: string; keys: KleKey[] }[]): unknown[] {
  return layouts.map(({ name, keys }) => {
    const ctx = buildErgonomicsContext(keys)
    return {
      name,
      keys,
      splitGap: detectSplitGap(keys),
      context: ctx && {
        clusters: ctx.rowClusters.map((c) => c.map((k) => keys.indexOf(k))),
        thumb: [...ctx.thumbSet],
        splitMidX: ctx.splitMidX,
        handMidX: ctx.handMidX,
      },
      missingRow: ctx ? (estimateRowCategoryFromClusters({ row: 99, col: 99 }, ctx.rowClusters) ?? null) : null,
      byPos: [...buildErgonomicsByPos(keys)].map(([pos, m]) => [pos, m.finger ?? null, m.hand ?? null, m.row ?? null]),
    }
  })
}

const range = (n: number, row: number, from = 0): string[] =>
  Array.from({ length: n }, (_, i) => `${row},${i + from}`)

function ansi60(): KleKey[] {
  return parseKle([
    [...range(13, 0), { w: 2 }, '0,13'],
    [{ w: 1.5 }, '1,0', ...range(12, 1, 1), { w: 1.5 }, '1,13'],
    [{ w: 1.75 }, '2,0', ...range(11, 2, 1), { w: 2.25 }, '2,12'],
    [{ w: 2.25 }, '3,0', ...range(10, 3, 1), { w: 2.75 }, '3,11'],
    [0, 1, 2, 3, 4, 5, 6, 7].flatMap((c) => [{ w: c === 3 ? 6.25 : 1.25 }, `4,${c}`]),
  ]).keys
}

function split(): KleKey[] {
  return parseKle([
    [...range(6, 0), { x: 3 }, ...range(6, 0, 6)],
    [...range(6, 1), { x: 3 }, ...range(6, 1, 6)],
    [{ x: 3 }, '2,0', '2,1', { x: 5 }, '2,2', '2,3'],
  ]).keys
}

/** Layouts on both sides of the row clustering and split gap thresholds. */
function thresholdLayouts(): { name: string; keys: KleKey[] }[] {
  const layout = (name: string, rows: unknown[][]) => ({ name, keys: parseKle(rows).keys })
  // Two rows whose centers are `dy` apart: one cluster below 0.5.
  const rows = [0.4375, 0.5, 0.5625, 0.625].map((dy) =>
    layout(`rows ${dy} apart`, [['0,0', '0,1'], [{ y: dy - 1 }, '1,0', '1,1']]),
  )
  // Gaps of 1, 2 and 1 + x: a split when the widest is over 1.5 times the next.
  const ratios = [2, 2.0625, 2.125, 2.25, 2.375].map((x) =>
    layout(`widest gap ${1 + x} over 2`, [['0,0', '0,1', { x: 1 }, '0,2', { x }, '0,3']]),
  )
  // Gaps of 0.5 and 0.5 + x: a split needs at least 1.5 units.
  const widths = [0.9375, 1].map((x) =>
    layout(`widest gap ${0.5 + x}`, [[{ w: 0.5 }, '0,0', { w: 0.5 }, '0,1', { x, w: 0.5 }, '0,2']]),
  )
  // A 2u tall key's center is half a unit below its row.
  const tall = layout('2u tall key', [['0,0', { h: 2 }, '0,1'], ['1,0']])
  return [...rows, ...ratios, ...widths, tall]
}

function main(): void {
  const sources = definitionSources()
  const definitions = sources.map((s) => {
    const def = JSON.parse(s.json) as KeyboardDefinition
    const { layout } = parseDefinitionLayout(def)
    return { name: s.name, keys: layout!.keys, labels: (def.layouts.labels ?? []) as Labels }
  })

  writeFixture('parser.json', recordParser())
  writeFixture('definitions.json', [
    ...sources.map((s) => ({ source: s.name, ...definitionFields(s.json) })),
    ...ODD_DEFINITIONS.map((json, i) => ({ source: `odd ${i}`, ...definitionFields(json) })),
  ])

  const labelSets: unknown[] = [
    ['Split BS'],
    ['Split BS', 'ISO Enter'],
    [['Row', 'ANSI', 'ISO']],
    [['Bottom Row', 'ANSI', 'Tsangan', 'WKL']],
    ['Split BS', ['Bottom', 'ANSI', 'Tsangan', 'WKL']],
    ['Opt A', ['Row', 'A', 'B', 'C']],
    [],
    [['only name'], 'a', [], ['one', 'x'], 7, ['many', 1, 2, 3, 4, 5, 6, 7, 8, 9]],
    Array.from({ length: 34 }, (_, i) => `o${i}`),
    Array.from({ length: 8 }, (_, i) => ['s', ...Array.from({ length: 9 + i * 3 }, () => 'c')]),
    ...definitions.filter((d) => d.labels.length > 0).map((d) => d.labels),
  ]
  writeFixture('layout-options.json', recordLayoutOptions(labelSets))

  const filterSets = [
    ...FILTER_SETS.map((s) => ({ name: s.name, keys: s.keys.map(makeKey), labels: s.labels })),
    ...definitions.filter((d) => d.labels.length > 0),
  ]
  writeFixture('filter.json', recordFilter(filterSets))
  writeFixture('rect-union.json', recordRectUnion())
  writeFixture('rotation.json', recordRotation())

  writeFixture(
    'ergonomics.json',
    recordErgonomics([
      { name: 'ansi60', keys: ansi60() },
      { name: 'split', keys: split() },
      { name: 'one row', keys: parseKle([['0,0', '0,1']]).keys },
      { name: 'one key', keys: parseKle([['0,0']]).keys },
      { name: 'empty', keys: [] },
      { name: 'seven rows', keys: parseKle(Array.from({ length: 8 }, (_, r) => range(3, r))).keys },
      ...thresholdLayouts(),
      ...definitions,
    ]),
  )

  const next = random(5)
  writeFixture('misc.json', {
    posKeys: [[0, 0], [3, 5], [12, 7], [99, 0], [-1, -1], [-0, NaN], [1e21, 1.5]].map(([a, b]) => ({
      input: [a, b],
      pos: posKey(a, b),
      encoder: encoderPosKey(a, b),
    })),
    isPosKey: ['0,0', '12,34', '', ',', '1,', ',1', '1,2,3', '-1,0', ' 1,0', '1,0\n', '１,０'].map((v) => [v, isPosKey(v)]),
    matrix: Array.from({ length: 60 }, (_, i) => {
      const rows = (i % 5) + 1
      const cols = (i % 19) + 1
      const length = Math.max(0, rows * Math.ceil(cols / 8) - (i % 3))
      const data = Array.from({ length }, () => Math.floor(next() * 256))
      return { data, rows, cols, pressed: [...parseMatrixState(data, rows, cols)] }
    }),
  })

  recordGeometry(definitions, ansi60(), split())
}

main()
