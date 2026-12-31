// SPDX-License-Identifier: GPL-2.0-or-later
// Records the goldens of the pipette-ui keyboard widget: the colour functions,
// and what KeyWidget and EncoderWidget draw, rendered to static SVG.
// Run from the repository root:
//   npx tsx scripts/port-goldens/pipette-ui-keyboard.ts

import { writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import * as React from 'react'
import { createElement, type ReactElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { KeyWidget } from '../../src/renderer/components/keyboard/KeyWidget'
import { EncoderWidget } from '../../src/renderer/components/keyboard/EncoderWidget'
import { shouldInvertText } from '../../src/renderer/components/keyboard/fill-luminance'
import { innerHeatmapFillForCell, outerHeatmapFillForCell } from '../../src/renderer/components/keyboard/heatmap-fill'
import { chartSeriesColor, paletteColorFromIntensity } from '../../src/renderer/utils/chart-palette'
import type { KleKey } from '../../src/shared/kle/types'
import type { TypingHeatmapCell } from '../../src/shared/types/typing-analytics'

// The renderer's .tsx files are compiled for the classic JSX runtime here.
Object.assign(globalThis, { React })

const ROOT = resolve(fileURLToPath(import.meta.url), '../../..')
const OUT_DIR = join(ROOT, 'src-tauri/crates/pipette-ui/tests/fixtures')
const THEMES = ['light', 'dark'] as const

function write(name: string, data: unknown): void {
  writeFileSync(join(OUT_DIR, name), `${JSON.stringify(data)}\n`)
}

/** A small deterministic generator, so a re-run records the same inputs. */
function random(seed: number): () => number {
  let state = seed >>> 0
  return () => {
    state = (state + 0x6d2b79f5) >>> 0
    let t = state
    t = Math.imul(t ^ (t >>> 15), t | 1)
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61)
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}

const next = random(7)
const pick = <T>(values: readonly T[]): T => values[Math.floor(next() * values.length)]
const chance = (p: number): boolean => next() < p

// ---------- Colours ----------

function recordColors(): void {
  const intensities = [-1, 0, 0.002, 0.0025, 0.003, 0.01, 0.1, 0.2, 0.25, 0.333, 0.5, 0.75, 0.9, 0.9999, 1, 2]
  const series = [[0, 1], [0, 2], [1, 2], [0, 5], [1, 5], [2, 5], [3, 5], [4, 5], [9, 5], [-1, 3], [1.7, 4], [0, 0], [1, -2]]
  const fills = [
    'var(--key-bg)', 'var(--key-bg-hover)', 'var(--key-mask-bg)', 'var(--key-bg-active)', 'var(--accent-alt)',
    'var(--key-bg-multi-selected)', 'var(--success)', '#ccffcc', 'var(--key-bg-duplicate)', 'var(--unknown)',
    '#ffffff', 'rgba(1, 2, 3, 0.5)', '', 'hsl(0, 60%, 50%)', 'hsl(30, 60%, 50%)', 'hsl(31, 60%, 50%)',
    'hsl(330, 65%, 60%)', 'hsl(329, 65%, 60%)', 'hsl(-20, 65%, 60%)', 'hsl(390, 65%, 60%)', 'hsl(220, 60%, 72%)',
    'HSL( 120 , 50% , 40.5% )', 'hsl(120 50% 40%)', 'hsl(120, 50, 40%)', 'hsl(., 50%, 40%)', 'hsl(1.2.3, 50%, 40%)',
    'hsl(120, 50%, 40%) ', 'hsla(120, 50%, 40%, 1)',
  ]
  const cells = new Map<string, TypingHeatmapCell>([
    ['0,0', { total: 100, tap: 40, hold: 60 }],
    ['0,1', { total: 10, tap: 10, hold: 0 }],
    ['0,2', { total: 1, tap: 0, hold: 1 }],
    ['0,3', { total: 0, tap: 0, hold: 0 }],
    ['1,0', { total: 5000, tap: 5000, hold: 0 }],
  ])
  const maxes = [
    { total: 5000, tap: 5000, hold: 60 },
    { total: 100, tap: 40, hold: 0 },
    { total: 0, tap: 0, hold: 0 },
    { total: 1000000, tap: 100, hold: 100 },
  ]
  const positions = ['0,0', '0,1', '0,2', '0,3', '1,0', '9,9']
  write('keyboard-colors.json', {
    intensity: THEMES.flatMap((theme) =>
      intensities.map((value) => ({ theme, value, color: paletteColorFromIntensity(value, theme) }))),
    series: THEMES.flatMap((theme) =>
      series.map(([index, total]) => ({ theme, index, total, color: chartSeriesColor(index, total, theme) }))),
    invert: THEMES.flatMap((theme) =>
      fills.map((fill) => ({ theme, fill, invert: shouldInvertText(fill, theme) }))),
    heatmap: {
      cells: [...cells.entries()],
      cases: THEMES.flatMap((theme) => maxes.flatMap((max) => positions.map((pos) => ({
        theme,
        max,
        pos,
        outer: outerHeatmapFillForCell(cells, max.hold, max.total, pos, theme),
        inner: innerHeatmapFillForCell(cells, max.tap, pos, theme),
      })))),
    },
  })
}

// ---------- Widgets ----------

function key(fields: Partial<KleKey>): KleKey {
  return {
    x: 0, y: 0, width: 1, height: 1, x2: 0, y2: 0, width2: 1, height2: 1,
    rotation: 0, rotationX: 0, rotationY: 0, color: '', labels: [], textColor: [], textSize: [],
    row: 0, col: 0, encoderIdx: -1, encoderDir: -1, layoutIndex: -1, layoutOption: -1,
    decal: false, nub: false, stepped: false, ghost: false,
    ...fields,
  }
}

const KEYS = [
  key({ x2: 0, width2: 1 }),
  key({ x: 2.5, y: 1, width: 2.25, width2: 2.25 }),
  // ISO enter and a stepped caps lock.
  key({ x: 13.75, y: 1, width: 1.25, height: 2, x2: -0.25, width2: 1.5, height2: 1 }),
  key({ x: 0, y: 2, width: 1.25, width2: 1.75, stepped: true }),
  key({ x: 4, y: 3, rotation: 15, rotationX: 4, rotationY: 3 }),
  key({ x: 9, y: 3, width: 1.5, width2: 1.5, rotation: -30, rotationX: 9.5, rotationY: 4 }),
]

const ENCODERS = [
  key({ x: 0, y: 0, encoderIdx: 0, encoderDir: 0 }),
  key({ x: 1.5, y: 2, width: 1.5, height: 1.25, width2: 1.5, height2: 1.25, encoderIdx: 1, encoderDir: 1 }),
  key({ x: 3, y: 1, rotation: 20, rotationX: 3, rotationY: 1, encoderIdx: 0, encoderDir: 1 }),
]

const SCALES = [0.3, 0.5, 0.7, 1, 1.3, 2]

const ENTITIES: Record<string, string> = { '&amp;': '&', '&lt;': '<', '&gt;': '>', '&quot;': '"', '&#x27;': "'" }

interface Drawn {
  tag: string
  text: string
  attrs: Record<string, string>
}

function drawn(element: ReactElement): Drawn[] {
  const markup = renderToStaticMarkup(createElement('svg', null, element))
  const elements: Drawn[] = []
  // The clip circle of a masked encoder is not drawn.
  const visible = markup.replace(/<defs>.*?<\/defs>/g, '')
  for (const match of visible.matchAll(/<(rect|path|circle|text)\b([^>]*?)(?:\/>|>([^<]*)<\/\1>)/g)) {
    const attrs: Record<string, string> = {}
    for (const attr of match[2].matchAll(/([\w-]+)="([^"]*)"/g)) attrs[attr[1]] = attr[2]
    const text = (match[3] ?? '').replace(/&(amp|lt|gt|quot|#x27);/g, (entity) => ENTITIES[entity])
    elements.push({ tag: match[1], text, attrs })
  }
  return elements
}

/** The parts of a drawn key: its face, flash, inner rectangle and legends. */
function parts(element: ReactElement): object {
  const elements = drawn(element)
  const paint = (e: Drawn) => ({ fill: e.attrs.fill, stroke: e.attrs.stroke, width: Number(e.attrs['stroke-width']) })
  const flash = elements.filter((e) => e.attrs['data-testid']?.startsWith('flash-overlay'))
  const shapes = elements.filter((e) => e.tag !== 'text' && !e.attrs['data-testid']?.startsWith('flash-overlay'))
  const [face, inner] = shapes
  return {
    face: paint(face),
    flash: flash.length > 0 ? flash[0].attrs.fill : null,
    inner: inner
      ? {
          ...paint(inner),
          x: Number(inner.attrs.x),
          y: Number(inner.attrs.y),
          w: Number(inner.attrs.width),
          h: Number(inner.attrs.height),
          rx: Number(inner.attrs.rx),
        }
      : null,
    labels: elements
      .filter((e) => e.tag === 'text' && e.text !== '')
      .map((e) => ({
        text: e.text,
        x: Number(e.attrs.x),
        y: Number(e.attrs.y),
        size: Number(e.attrs['font-size']),
        fill: e.attrs.fill,
      })),
  }
}

const OVERRIDES = [
  { outer: 'A', inner: '', masked: false },
  { outer: '!\n1', inner: '', masked: false },
  { outer: 'SET\nCOLOR\nLAYER0', inner: '', masked: false },
  { outer: '1\n2\n\n4', inner: '', masked: false },
  { outer: 'a\nb\nc\nd\ne', inner: '', masked: false },
  { outer: '', inner: '', masked: false },
  { outer: '変換 <&>', inner: '', masked: false },
  { outer: 'LT 1', inner: 'Space', masked: true },
  { outer: 'LSft', inner: '(\n8', masked: true },
  { outer: 'a\nb\nc', inner: 'd\ne\nf', masked: true },
  { outer: '', inner: '', masked: true },
]

const HEAT = [null, 'hsl(0, 60%, 50%)', 'hsl(220, 60%, 72%)', 'hsl(15, 65%, 52%)', 'hsl(120, 65%, 57%)']
const CUSTOM = [null, null, 'hsl(200, 60%, 40%)', 'var(--key-bg-duplicate)', '#123456', 'rgba(10, 20, 30, 0.4)']

function keyState(): Record<string, unknown> {
  return {
    pressed: chance(0.12),
    selected: chance(0.3),
    selectedMaskPart: chance(0.4),
    selectedFill: !chance(0.15),
    multiSelected: chance(0.15),
    highlighted: chance(0.12),
    everPressed: chance(0.12),
    flashed: chance(0.15),
    remapped: chance(0.25),
    heatmapOuterFill: chance(0.25) ? pick(HEAT) : null,
    heatmapInnerFill: chance(0.25) ? pick(HEAT) : null,
    customFill: chance(0.25) ? pick(CUSTOM) : null,
  }
}

const REMAP: Record<string, string> = { KC_A: 'KC_B', KC_8: '(\n8', KC_SPACE: 'Spc', KC_1: 'KC_GRAVE' }
const remapLabel = (qmkId: string): string => REMAP[qmkId] ?? qmkId

const KEYCODES = [
  'KC_A', 'KC_1', 'KC_NO', 'KC_TRNS', 'KC_ENTER', 'MO(1)', 'TD(0)', 'QK_BOOT', 'UNKNOWN',
  'LT1(KC_SPACE)', 'LT2(KC_A)', 'LSFT(KC_8)', 'LCTL_T(KC_BSPACE)', 'RSFT_T(KC_1)', 'LM1(MOD_LSFT)',
  'LCTL(KC_NO)', 'SH_T(KC_SPACE)', 'LALT(KC_A)',
]

function recordWidgets(): void {
  const keyCases: object[] = []
  const addKey = (k: number, scale: number, theme: 'light' | 'dark', props: Record<string, unknown>) => {
    // `remapLabel: true` in a case's props stands for the function above.
    const element = createElement(KeyWidget, {
      kleKey: KEYS[k],
      keycode: 'KC_A',
      scale,
      effectiveTheme: theme,
      ...props,
      remapLabel: props.remapLabel === true ? remapLabel : undefined,
    })
    keyCases.push({ key: k, scale, theme, props, drawn: parts(element) })
  }
  for (const [k] of KEYS.entries()) {
    for (const scale of SCALES) {
      for (const labelOverride of OVERRIDES) addKey(k, scale, 'light', { labelOverride })
    }
  }
  for (let i = 0; i < 600; i++) {
    const labelOverride = pick(OVERRIDES)
    addKey(Math.floor(next() * KEYS.length), pick(SCALES), pick(THEMES), { labelOverride, ...keyState() })
  }
  for (const keycode of KEYCODES) {
    addKey(0, 1, 'light', { keycode })
    addKey(0, 1, 'dark', { keycode, remapLabel: true })
    addKey(1, 1, 'light', { keycode, maskKeycode: 'KC_B' })
  }

  const encoderCases: object[] = []
  const addEncoder = (k: number, scale: number, keycode: string, props: Record<string, unknown>) => {
    const element = createElement(EncoderWidget, { kleKey: ENCODERS[k], keycode, scale, ...props })
    encoderCases.push({ key: k, scale, keycode, props, drawn: parts(element) })
  }
  for (const [k] of ENCODERS.entries()) {
    for (const scale of [0.5, 1, 2]) {
      for (const keycode of KEYCODES) {
        addEncoder(k, scale, keycode, {})
        addEncoder(k, scale, keycode, { selected: true })
        addEncoder(k, scale, keycode, { selected: true, selectedMaskPart: true, flashed: true })
        addEncoder(k, scale, keycode, { remapped: true })
      }
    }
  }
  write('keyboard-widgets.json', { keys: KEYS, encoders: ENCODERS, remap: REMAP, keyCases, encoderCases })
}

recordColors()
recordWidgets()
