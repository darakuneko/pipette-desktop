// SPDX-License-Identifier: GPL-2.0-or-later
// The rows the Analyze golden scenarios run on: the keymap and figures of the
// e2e analyze seed (e2e-tauri/helpers/analyze-seed.ts), as query answers.

import { parseKle } from '../../src/shared/kle/kle-parser'
import type {
  TypingBigramTopEntry,
  TypingBksMinuteRow,
  TypingDailySummary,
  TypingDurationCell,
  TypingHeatmapByCell,
  TypingKeymapSnapshot,
  TypingLayerUsageRow,
  TypingMatrixCellDailyRow,
  TypingMatrixCellRow,
  TypingMinuteStatsRow,
  TypingRolloverMinuteRow,
  TypingSessionRow,
  PeakRecords,
} from '../../src/shared/types/typing-analytics'

export const DAY_MS = 86_400_000
export const MINUTE_MS = 60_000
export const ROWS = 5
export const COLS = 14
export const LAYERS = 3
/** Sunday 15 March 2026, 12:00 in Tokyo. */
export const NOW_MS = Date.UTC(2026, 2, 15, 3, 0)

let state = 20261231
export function random(): number {
  state = (state * 48271) % 2147483647
  return state / 2147483647
}
const int = (min: number, max: number): number => min + Math.floor(random() * (max - min + 1))

const LAYER_OPS: Record<string, string> = {
  '0,0,0': 'MO(1)', '0,0,1': 'LT1(KC_ESC)', '0,0,2': 'TG(2)', '0,0,3': 'TO(1)', '0,0,4': 'OSL(2)',
}
const ALPHA: Record<string, string> = {
  '0,1,0': 'KC_A', '0,1,1': 'KC_B', '0,1,2': 'KC_C', '0,1,3': 'KC_D', '0,1,4': 'KC_E', '0,1,5': 'KC_F',
  '0,1,6': 'KC_G', '0,1,7': 'KC_H', '0,1,8': 'KC_I', '0,1,9': 'KC_J', '0,1,10': 'KC_K', '0,1,11': 'KC_L',
  '0,1,12': 'KC_M', '0,1,13': 'KC_BSPACE',
}
const HOME: Record<string, string> = {
  '0,2,0': 'KC_N', '0,2,1': 'KC_O', '0,2,2': 'KC_P', '0,2,3': 'KC_Q', '0,2,4': 'KC_R', '0,2,5': 'KC_S',
  '0,2,6': 'KC_T', '0,2,7': 'KC_U', '0,2,8': 'KC_V', '0,2,9': 'KC_W',
}
const BOTTOM: Record<string, string> = {
  '0,3,0': 'KC_LSHIFT', '0,3,1': 'LSFT(KC_A)', '0,3,2': 'LCTL_T(KC_Z)', '0,3,3': 'KC_X', '0,3,4': 'KC_Y',
  '0,3,5': 'M0', '0,3,6': 'M20', '0,3,7': 'TD(1)', '0,3,8': 'QK_BOOT', '0,3,9': 'RAG_T(KC_NO)',
  '0,4,4': 'KC_SPACE', '0,4,5': 'LT2(KC_SPACE)', '0,4,6': 'KC_ENTER', '0,4,7': 'SH_T(KC_B)',
  '1,0,0': 'KC_F1', '1,1,0': 'KC_1', '1,1,1': 'MO(2)', '2,1,0': 'KC_UP', '2,1,1': 'LT3(KC_SPACE)',
}

export function keymap(): string[][][] {
  const fixed: Record<string, string> = { ...LAYER_OPS, ...ALPHA, ...HOME, ...BOTTOM }
  return Array.from({ length: LAYERS }, (_, l) =>
    Array.from({ length: ROWS }, (_, r) =>
      Array.from({ length: COLS }, (_, c) => fixed[`${l},${r},${c}`] ?? (l === 0 ? 'KC_NO' : 'KC_TRNS'))))
}

/** A split 5 x 14 board: a number row, three letter rows and a thumb row, an
 * encoder and a decal. */
export function layout() {
  const rows: unknown[][] = []
  for (let r = 0; r < ROWS; r += 1) {
    const row: unknown[] = []
    for (let c = 0; c < COLS; c += 1) {
      if (c === 7) row.push({ x: 2.5 })
      if (r === 4 && c === 0) row.push({ y: 0.25 })
      row.push(`${r},${c}`)
    }
    rows.push(row)
  }
  rows.push([{ x: 7 }, '0,0\n\n\n\n\n\n\n\n\ne', { d: true }, '9,9'])
  rows.push(['0,0\n\n\n\ne'])
  return parseKle(rows)
}

export function snapshot(vialProtocol: number | null = 6): TypingKeymapSnapshot {
  return {
    uid: 'doc-ta-keyboard-1',
    machineHash: 'h',
    productName: 'GPK60-63R (docs)',
    savedAt: NOW_MS - 21 * DAY_MS,
    layers: LAYERS,
    matrix: { rows: ROWS, cols: COLS },
    keymap: keymap(),
    layout: layout(),
    ...(vialProtocol === null ? {} : { vialProtocol }),
  }
}

/** Minutes spread over 21 days, plus some at the edges of each hour. */
export function minuteRows(endMs: number = NOW_MS): TypingMinuteStatsRow[] {
  const rows: TypingMinuteStatsRow[] = []
  for (let day = 20; day >= 0; day -= 1) {
    const base = endMs - day * DAY_MS
    for (const hour of [-12, -11, -5, -3, -1, 0, 4, 8, 11]) {
      if (random() < 0.35) continue
      for (let m = 0; m < int(1, 4); m += 1) {
        const keystrokes = random() < 0.05 ? 1 : int(2, 420)
        const p50 = int(60, 900)
        const gap = random() < 0.08
        rows.push({
          minuteMs: base + hour * 3_600_000 + m * MINUTE_MS * int(1, 9),
          keystrokes: random() < 0.04 ? 0 : keystrokes,
          activeMs: int(500, 60_000),
          intervalMinMs: gap ? null : int(0, 60),
          intervalP25Ms: gap ? null : p50 - int(0, 50),
          intervalP50Ms: gap ? null : p50 + random(),
          intervalP75Ms: gap ? null : p50 + int(0, 2000),
          intervalMaxMs: gap ? null : p50 + int(0, 20_000),
          pollP50Ms: random() < 0.3 ? null : 18 + random() * 6,
          pollP95Ms: random() < 0.3 ? null : 22 + random() * 30,
        })
      }
    }
  }
  return rows.sort((a, b) => a.minuteMs - b.minuteMs)
}

export function bksRows(minutes: readonly TypingMinuteStatsRow[]): TypingBksMinuteRow[] {
  return minutes.filter((_, i) => i % 3 === 0).map((r) => ({ minuteMs: r.minuteMs, backspaceCount: int(0, 30) }))
}

export function rolloverRows(minutes: readonly TypingMinuteStatsRow[]): TypingRolloverMinuteRow[] {
  return minutes.filter((_, i) => i % 2 === 0).map((r) => {
    const on = int(1, 200)
    return { minuteTs: r.minuteMs, oc: int(0, on), on }
  })
}

export function sessions(endMs: number = NOW_MS): TypingSessionRow[] {
  const lengths = [0, -5, 1000, 4 * MINUTE_MS, 5 * MINUTE_MS, 12 * MINUTE_MS, 20 * MINUTE_MS, 45 * MINUTE_MS,
    90 * MINUTE_MS, 3 * 3_600_000, 5 * 3_600_000, 61_500]
  return lengths.map((d, i) => {
    const startMs = endMs - (i % 9) * DAY_MS - int(0, 3600) * 1000
    return { id: `s${i}`, startMs, endMs: startMs + d }
  })
}

export function daily(minutes: readonly TypingMinuteStatsRow[]): TypingDailySummary[] {
  const map = new Map<string, TypingDailySummary>()
  for (const r of minutes) {
    const d = new Date(r.minuteMs)
    const date = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
    const entry = map.get(date) ?? { date, keystrokes: 0, activeMs: 0 }
    entry.keystrokes += r.keystrokes
    entry.activeMs += r.activeMs
    map.set(date, entry)
  }
  return [...map.values()]
}

export function matrixCells(): TypingMatrixCellRow[] {
  const cells: TypingMatrixCellRow[] = []
  for (let layer = 0; layer < LAYERS; layer += 1) {
    for (let row = 0; row < ROWS; row += 1) {
      for (let col = 0; col < COLS; col += 1) {
        if (random() < (layer === 0 ? 0.2 : 0.85)) continue
        const count = int(1, 900)
        const hold = random() < 0.5 ? int(0, count) : 0
        cells.push({ layer, row, col, count, tap: count - hold, hold })
      }
    }
  }
  return cells
}

export function heatmapByCell(cells: readonly TypingMatrixCellRow[], layer: number): TypingHeatmapByCell {
  return Object.fromEntries(
    cells.filter((c) => c.layer === layer).map((c) => [`${c.row},${c.col}`, { total: c.count, tap: c.tap, hold: c.hold }]),
  )
}

export function matrixByDay(endMs: number = NOW_MS): TypingMatrixCellDailyRow[] {
  const rows: TypingMatrixCellDailyRow[] = []
  for (let day = 69; day >= 0; day -= 3) {
    const d = new Date(endMs - day * DAY_MS)
    const dayMs = new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime()
    for (let i = 0; i < 12; i += 1) {
      const count = int(0, 400)
      rows.push({ dayMs, layer: 0, row: int(0, 4), col: int(0, 13), count, tap: count, hold: 0 })
    }
  }
  return rows
}

export function layerUsage(): TypingLayerUsageRow[] {
  return [{ layer: 0, keystrokes: 5000 }, { layer: 2, keystrokes: 320 }, { layer: 1, keystrokes: 0 }, { layer: 5, keystrokes: 7 }]
}

export function durationCells(): TypingDurationCell[] {
  return matrixCells().map((c) => {
    const hist = Array.from({ length: 8 }, (_, i) => int(0, [1, 3, 6, 8, 6, 3, 1, 1][i] * 40))
    const durationSamples = random() < 0.1 ? int(0, 4) : hist.reduce((a, b) => a + b, 0)
    return { row: c.row, col: c.col, layer: c.layer, durationSamples, hist, sum: durationSamples * int(60, 260) + random(), sumSq: durationSamples * int(10_000, 70_000) }
  })
}

const HIST = [1, 3, 6, 8, 6, 3, 1, 0]
export function bigrams(): TypingBigramTopEntry[] {
  // Letters A-W, space, enter, LT2(Space), Backspace and an unmapped code.
  const codes = [4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 17, 18, 22, 23, 44, 40, 0x422c, 42, 999]
  const entries: TypingBigramTopEntry[] = []
  for (let i = 0; i < 160; i += 1) {
    const prev = codes[int(0, codes.length - 1)]
    const curr = i % 13 === 0 ? prev : codes[int(0, codes.length - 1)]
    const scale = i < 20 ? int(40, 90) : int(0, 9)
    const hist = HIST.map((h) => h * scale + int(0, 3))
    const count = hist.reduce((a, b) => a + b, 0)
    const overlap = random() < 0.5
    entries.push({
      ngramId: `${prev}_${curr}`,
      count,
      hist,
      avgIki: random() < 0.05 ? null : int(50, 900) + random(),
      sd: random() < 0.1 ? null : int(5, 300) + random(),
      ...(overlap ? { overlapCount: int(0, count), overlapN: count } : { overlapCount: null, overlapN: null }),
    } as TypingBigramTopEntry)
  }
  const unique = new Map(entries.map((e) => [e.ngramId, e]))
  return [...unique.values()].sort((a, b) => b.count - a.count)
}

export function trigrams(): TypingBigramTopEntry[] {
  return ['4_5_6', '8_44_4', '17_18_22', '11_8_15'].map((ngramId, i) => ({ ngramId, count: 40 - i * 3, hist: HIST, avgIki: 180.5 + i, sd: null }))
}

export function peaks(): PeakRecords {
  return {
    peakWpm: { value: 92.34, atMs: NOW_MS - 3 * DAY_MS },
    lowestWpm: { value: 8.05, atMs: NOW_MS - 9 * DAY_MS },
    peakKeystrokesPerMin: { value: 1412, atMs: NOW_MS - 2 * DAY_MS },
    peakKeystrokesPerDay: { value: 45_678, day: '2026-03-02' },
    longestSession: { durationMs: 17_232_000, startedAtMs: NOW_MS - 6 * DAY_MS },
  }
}

export const NO_PEAKS: PeakRecords = {
  peakWpm: null, lowestWpm: null, peakKeystrokesPerMin: null, peakKeystrokesPerDay: null, longestSession: null,
}

/** The zones the local-day calculations are recorded in: no daylight saving,
 * the change on a weekend night, a half-hour change and changes at
 * midnight. */
export const ZONES = ['Asia/Tokyo', 'UTC', 'America/New_York', 'Australia/Lord_Howe', 'America/Santiago']

/** Noons around the daylight saving changes of those zones. */
export const CHANGE_DAYS = [Date.UTC(2026, 2, 8, 15), Date.UTC(2026, 3, 5, 0), Date.UTC(2026, 8, 6, 15), Date.UTC(2026, 10, 1, 15)]
