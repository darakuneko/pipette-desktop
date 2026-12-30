// SPDX-License-Identifier: GPL-2.0-or-later
// Goldens of the drawing geometry: the keyboard components are rendered to
// static markup and their coordinates read back.

import { writeFixture, render, renderInSvg, type Element } from './pipette-layout-common'
import { createElement } from 'react'
import { parseKle } from '../../src/shared/kle/kle-parser'
import { repositionLayoutKeys, filterVisibleKeys } from '../../src/shared/kle/filter-keys'
import { posKey } from '../../src/shared/kle/pos-key'
import type { KleKey } from '../../src/shared/kle/types'
import { KeyWidget } from '../../src/renderer/components/keyboard/KeyWidget'
import { EncoderWidget } from '../../src/renderer/components/keyboard/EncoderWidget'
import { KeyboardWidget } from '../../src/renderer/components/keyboard/KeyboardWidget'
import * as constants from '../../src/renderer/components/keyboard/constants'
import { keyCorners, keyCenter } from '../../src/renderer/components/keyboard/key-geometry'
import {
  buildMatrixWires,
  rowLabelPitch,
  colLabelPitch,
} from '../../src/renderer/components/keyboard/matrix-wires'
import {
  makeKey,
  makeColumnStackKeys,
} from '../../src/renderer/components/keyboard/__tests__/kle-test-keys'

interface Layout {
  name: string
  keys: KleKey[]
  labels: (string | string[])[]
}

const SCALES = [0.3, 0.5, 0.75, 1, 1.25, 2]

const number = (v: string): number => Number(v)

function anchor(text: Element): number[] {
  return [number(text.attrs.x), number(text.attrs.y), number(text.attrs['font-size'])]
}

function rect(e: Element): number[] {
  return ['x', 'y', 'width', 'height', 'rx'].map((a) => number(e.attrs[a]))
}

function face(e: Element): unknown {
  if (e.tag === 'path') return { path: e.attrs.d }
  return { rect: rect(e) }
}

const texts = (g: Element): Element[] => g.children.filter((c) => c.tag === 'text')

const lines = (n: number): string => Array.from({ length: n }, (_, i) => `l${i}`).join('\n')

function keyRecord(kleKey: KleKey, scale: number): unknown {
  const draw = (outer: string, inner: string, masked: boolean): Element =>
    renderInSvg(
      createElement(KeyWidget, { kleKey, keycode: 'x', scale, labelOverride: { outer, inner, masked } }),
    )
  const plain = [1, 2, 3, 4, 5].map((n) => texts(draw(lines(n), '', false)).map(anchor))
  const masked = [1, 2, 3].map((n) => draw(lines(n), lines(n), true))
  const inner = masked[0].children.find((c) => c.attrs['data-testid'] === 'mask-inner-rect')
  const split = masked.map((g, i) => {
    const all = texts(g).map(anchor)
    const outerCount = Math.min(i + 1, 2)
    return { outer: all.slice(0, outerCount), inner: all.slice(outerCount) }
  })
  const g = masked[0]
  const center = keyCenter(kleKey, scale)
  return {
    face: face(g.children[0]),
    transform: g.attrs.transform ?? null,
    inner: inner ? rect(inner) : null,
    plain,
    masked: split,
    corners: keyCorners(kleKey, constants.KEY_UNIT * scale, constants.KEY_SPACING * scale),
    center: [center.x, center.y],
  }
}

function encoderRecord(kleKey: KleKey, scale: number): unknown {
  const draw = (keycode: string): Element =>
    renderInSvg(createElement(EncoderWidget, { kleKey, keycode, scale }))
  const plain = [1, 2, 3].map((n) => draw(lines(n)))
  const masked = draw('LSFT_T(KC_A)')
  const circle = plain[0].children[0]
  const clip = masked.children[0].children[0].children[0]
  const inner = masked.children.find((c) => c.tag === 'rect')!
  return {
    circle: ['cx', 'cy', 'r'].map((a) => number(circle.attrs[a])),
    transform: plain[0].attrs.transform ?? null,
    plain: plain.map((g) => texts(g).map(anchor)),
    mask: {
      clipRadius: number(clip.attrs.r),
      inner: rect(inner),
      labels: texts(masked).map(anchor),
    },
  }
}

const SYNTHETIC: unknown[][][] = [
  [[{ x: 0.25, w: 1.25, h: 2, w2: 1.5, h2: 1, x2: -0.25 }, '0,0']],
  [[{ w: 1.5, h: 2, w2: 2.25, h2: 1, x2: -0.75, y2: 1 }, '0,0']],
  [[{ w: 1.25, w2: 1.75, l: true }, '0,0']],
  [[{ r: 15, rx: 3, ry: 2, x: 0.5 }, '0,0']],
  [[{ r: -22.5, rx: 6.5, ry: 4.25, w: 1.25, h: 2, w2: 1.5, h2: 1, x2: -0.25 }, '0,0']],
  [[{ r: 90 }, '0,0']],
  [[{ r: 180, rx: 1, ry: 1 }, '0,0']],
  [[{ x2: 5 }, '0,0']],
  [[{ w: 0.1, h: 0.1 }, '0,0']],
  [[{ w: 6.25 }, '0,0', { h: 2 }, '0,1']],
  [[{ r: 30, rx: 2, ry: 2 }, '0,0\n\n\n\n\n\n\n\n\ne', '0,1\n\n\n\n\n\n\n\n\ne']],
]

/** One key of each shape and position. */
function distinct(keys: KleKey[]): KleKey[] {
  const seen = new Map<string, KleKey>()
  for (const k of keys) {
    const id = JSON.stringify([k.x, k.y, k.width, k.height, k.x2, k.y2, k.width2, k.height2, k.rotation, k.rotationX, k.rotationY, k.encoderIdx >= 0])
    seen.set(id, k)
  }
  return [...seen.values()]
}

function recordKeys(keys: KleKey[]): unknown[] {
  return keys.flatMap((kleKey, i) => {
    // Every scale for every seventh key, scale 1 for the rest.
    const scales = i % 7 === 0 ? SCALES : [1]
    return scales.map((scale) => ({
      key: kleKey,
      scale,
      ...(kleKey.encoderIdx >= 0
        ? { encoder: encoderRecord(kleKey, scale) }
        : { widget: keyRecord(kleKey, scale) }),
    }))
  })
}

function viewBox(svg: Element): number[] {
  return svg.attrs.viewBox.split(' ').map(number)
}

function keyboard(
  keys: KleKey[],
  options: Map<number, number>,
  scale: number,
  matrixWires?: Map<string, { row: number; col: number }>,
): Element {
  return render(
    createElement(KeyboardWidget, { keys, keycodes: new Map(), layoutOptions: options, scale, matrixWires }),
  )
}

function boundsRecords(layouts: Layout[]): unknown[] {
  return layouts.map((layout) => {
    const counts = layout.labels.map((l) => (typeof l === 'string' ? 2 : Math.max(1, l.length - 1)))
    const choices: number[][] = [[]]
    if (counts.length > 0) {
      choices.push(counts.map(() => 0), counts.map((c) => c - 1))
      for (let n = 1; n < 8; n++) choices.push(counts.map((c, i) => (n * (i + 1)) % c))
    }
    const cases = choices.flatMap((choice) =>
      (choice.length === 0 ? SCALES : [1]).map((scale) => {
        const options = new Map(choice.map((v, i) => [i, v]))
        const visible = filterVisibleKeys(repositionLayoutKeys(layout.keys, options), options)
        return {
          options: [...options],
          scale,
          visible: visible.map((k) => [k.x, k.y, k.rotationX, k.rotationY]),
          viewBox: viewBox(keyboard(layout.keys, options, scale)),
        }
      }),
    )
    return { name: layout.name, keys: layout.keys, cases }
  })
}

type Cells = [string, { row: number; col: number }][]

interface WireCase {
  keys: KleKey[]
  cells?: Cells
  scale?: number
  fontSize: number
}

function wireRecord({ keys, cells = [], scale = 1, fontSize }: WireCase): unknown {
  return {
    cells: cells.map(([pos, c]) => [pos, c.row, c.col]),
    scale,
    fontSize,
    layout: buildMatrixWires(keys, new Map(cells), scale, fontSize),
  }
}

/** The scenarios of matrix-wires.test.ts. */
function wireCases(layouts: Layout[]): WireCase[] {
  const k = (row: number, col: number, x = 0, y = 0, more: Partial<KleKey> = {}): KleKey =>
    makeKey({ row, col, x, y, ...more })
  const cellsFor = (list: [number, number, number, number][]): Cells =>
    list.map(([r, c, row, col]) => [posKey(r, c), { row, col }])
  const units = (px: number): number => px / constants.KEY_UNIT
  const pitch = colLabelPitch(8)
  const rows = (keys: KleKey[], fontSize: number): WireCase => ({ keys, fontSize })
  const half = (r: number, rx: number, rowBase: number): unknown[][] => [
    [{ r, rx, ry: 1, y: -1, x: 0 }, ...[0, 1, 2, 3, 4].map((c) => `${rowBase},${c}`)],
    [0, 1, 2, 3, 4].map((c) => `${rowBase + 1},${c}`),
    [0, 1, 2, 3, 4].map((c) => `${rowBase + 2},${c}`),
  ]
  return [
    rows([k(2, 3, 4, 1, { rotation: 15, rotationX: 4.5, rotationY: 1.5 })], 10),
    rows([k(0, 0, 0, 0, { width: 1.25, x2: 0.25, width2: 1, height2: 2 })], 10),
    rows([k(0, 0), k(0, 1, 1, 0, { decal: true })], 10),
    rows([k(0, 0), k(-1, -1, 1, 0, { encoderIdx: 0, encoderDir: 0 })], 10),
    rows([k(0, 0), k(0, 0, 5)], 10),
    rows([k(2, 5)], 10),
    { keys: [k(0, 0), k(1, 1, 1)], cells: cellsFor([[0, 0, 9, 1], [1, 1, 9, 0]]), fontSize: 10 },
    rows([k(3, 0, 0, 3), k(0, 2, 2, 0), k(1, 1, 1, 1)], 10),
    rows([k(0, 0, 5), k(0, 1)], 8),
    rows([k(0, 0, 0, 5), k(1, 0)], 8),
    rows([k(0, 0), k(1, 1, 1), k(2, 2, 2)], 20),
    rows([k(0, 0), k(1, 1, 0, 1), k(2, 2, 0, 2)], 20),
    rows(makeColumnStackKeys(), 20),
    rows([k(0, 0), k(1, 0, 0, 5)], 8),
    rows([k(0, 0), k(1, 0, 0, 1), k(2, 0)], 10),
    rows([k(0, 0), k(1, 0, 0, units(8)), k(2, 0, 0, units(16))], 10),
    rows([k(0, 0, 0, 0, { height: 0 }), k(1, 0, 0, units(rowLabelPitch(10)), { height: 0 })], 10),
    rows([], 12),
    rows([k(3, 0, 0, 3), k(7, 0, 0, 3 - units(0.3))], 8),
    rows([k(0, 3, 3), k(0, 7, 3 - units(0.3))], 8),
    rows([k(0, 0), k(1, 1, 1, 1)], 10),
    rows([k(0, 0), k(1, 0, 0, 1)], 10),
    {
      keys: [k(0, 10), k(1, 11, units(pitch * 0.75)), k(2, 12, units(pitch * 1.5))],
      cells: cellsFor([[0, 10, 0, 0], [1, 11, 1, 0], [2, 12, 2, 0]]),
      fontSize: 8,
    },
    {
      keys: [k(0, 20, units(pitch * 1.2)), k(1, 21, 0, 0.25), k(2, 22, units(pitch), 0.25)],
      cells: cellsFor([[0, 20, 0, 0], [1, 21, 1, 0], [2, 22, 2, 0]]),
      fontSize: 8,
    },
    rows(parseKle([...half(15, 1, 0), ...half(-15, 8, 3)]).keys, 10),
    rows([k(0, 0), k(4, 0, 10)], 8),
    {
      keys: [k(0, 50), k(1, 51, units(500)), k(2, 52, units(pitch * 0.5)), k(3, 53, units(500 + pitch * 0.5))],
      cells: cellsFor([[0, 50, 0, 0], [1, 51, 0 + 1, 0], [2, 52, 2, 1], [3, 53, 3, 1]]),
      fontSize: 8,
    },
    ...layouts.flatMap((l) => SCALES.map((scale) => ({ keys: l.keys, scale, fontSize: constants.keyLabelFontSize(scale) }))),
    ...layouts.map((l) => ({
      keys: l.keys,
      // Positions swapped around, as View Matrix overrides.
      cells: l.keys.map((key, i): Cells[number] => [posKey(key.row, key.col), { row: i % 4, col: (i * 7) % 11 }]),
      fontSize: 12,
    })),
  ]
}

/** The overlay as KeyboardWidget draws it: bounds with the gutters, label
 *  positions and stroke sizes. */
function overlayRecord(keys: KleKey[], scale: number): unknown {
  const cells = new Map<string, { row: number; col: number }>()
  const svg = keyboard(keys, new Map(), scale, cells)
  const overlay = svg.children.find((c) => c.attrs['data-testid'] === 'matrix-wires')!
  const circle = overlay.children.find((c) => c.tag === 'circle')
  return {
    scale,
    viewBox: viewBox(svg),
    strokeWidth: circle ? number(circle.attrs['stroke-width']) : null,
    nodeRadius: circle ? number(circle.attrs.r) : null,
    labels: texts(overlay).map((t) => [number(t.attrs.x), number(t.attrs.y)]),
  }
}

export function recordGeometry(definitions: Layout[], ansi: KleKey[], splitKeys: KleKey[]): void {
  const synthetic: Layout[] = SYNTHETIC.map((rows, i) => ({
    name: `synthetic ${i}`,
    keys: parseKle(rows).keys,
    labels: [],
  }))
  const all = [...synthetic, ...definitions]

  writeFixture('constants.json', {
    keyUnit: constants.KEY_UNIT,
    keySpacing: constants.KEY_SPACING,
    keyFaceInset: constants.KEY_FACE_INSET,
    keyRoundness: constants.KEY_ROUNDNESS,
    keyboardPadding: constants.KEYBOARD_PADDING,
    fontSizes: [0, 0.3, 0.66, 0.7, 0.9, 1, 1.01, 3].map((s) => [s, constants.keyLabelFontSize(s)]),
    pitches: [8, 9.5, 12].map((f) => [f, rowLabelPitch(f), colLabelPitch(f)]),
  })
  writeFixture('widgets.json', recordKeys(distinct(all.flatMap((l) => l.keys))))
  writeFixture('bounds.json', boundsRecords([{ name: 'empty', keys: [], labels: [] }, ...all]))

  const wired: Layout[] = [
    ...definitions.filter((d) => d.name !== 'e2e_test_001_32layers.json'),
    { name: 'ansi60', keys: ansi, labels: [] },
    { name: 'split', keys: splitKeys, labels: [] },
  ]
  // Key sets are written once and referred to by their index.
  const sets: KleKey[][] = []
  const setOf = (keys: KleKey[]): number => {
    const id = JSON.stringify(keys)
    const found = sets.findIndex((other) => JSON.stringify(other) === id)
    return found >= 0 ? found : sets.push(keys) - 1
  }
  writeFixture('wires.json', {
    cases: wireCases(wired).map((c) => ({ set: setOf(c.keys), ...(wireRecord(c) as object) })),
    overlays: wired.flatMap((l) =>
      [0.3, 1, 1.5].map((scale) => ({ set: setOf(l.keys), ...(overlayRecord(l.keys, scale) as object) })),
    ),
    sets,
  })
}
