// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { beforeEach, describe, expect, it } from 'vitest'
import { parseRange } from '../tools/args'
import {
  getRollover,
  getStreakGoal,
  getTypingProfile,
  getTypingSummary,
  getWeeklyReport,
  getWpmTrend,
} from '../tools/analytics-typing'
import {
  getBigramStats,
  getErgonomics,
  getKeyHeatmap,
  getLayerUsage,
  getTappingTermAnalysis,
  TAPPING_TERM_CAVEAT,
} from '../tools/analytics-keys'
import { candidateLayoutMap, compareLayouts } from '../tools/analytics-compare'
import { installApi, NOW, SNAPSHOT, testContext, UID, type ApiMock } from './mcp-tools-fixtures'

let api: ApiMock
beforeEach(() => {
  api = installApi()
})

describe('parseRange', () => {
  const context = testContext()
  it('reads the presets, all and local dates', () => {
    const today = new Date(NOW)
    const midnight = (daysBack: number) =>
      new Date(today.getFullYear(), today.getMonth(), today.getDate() - daysBack).getTime()
    expect(parseRange({}, context)).toEqual({ fromMs: midnight(29), toMs: NOW })
    expect(parseRange({ range: '7d' }, context)).toEqual({ fromMs: midnight(6), toMs: NOW })
    expect(parseRange({ range: 'all' }, context)).toEqual({ fromMs: 0, toMs: NOW })
    expect(parseRange({ range: { since: '2026-06-01', until: '2026-06-02' } }, context)).toEqual({
      fromMs: Date.parse('2026-06-01T00:00:00'),
      toMs: Date.parse('2026-06-03T00:00:00'),
    })
  })

  it('rejects anything else', () => {
    expect(() => parseRange({ range: '1y' }, context)).toThrow('range must be')
    expect(() => parseRange({ range: { since: 'June' } }, context)).toThrow('range.since')
    expect(() => parseRange({ range: { since: '2026-02-30' } }, context)).toThrow('range.since')
    expect(() => parseRange({ range: { since: '2026-01-01', until: '2026-13-01' } }, context)).toThrow('range.until')
    expect(() => parseRange({ range: { since: '2026-06-10', until: '2026-06-01' } }, context)).toThrow('before')
  })
})

describe('typing tools', () => {
  it('summarizes volume, speed, sessions and peaks', async () => {
    const result = await getTypingSummary({ range: '7d' }, testContext())
    expect(result).toMatchObject({
      uid: UID,
      deviceScope: 'all',
      keystrokes: 6000,
      activeDays: 3,
      wpm: 40,
      backspacePercent: 5,
      sessions: { count: 2, totalMinutes: 15, averageMinutes: 7.5 },
      peaks: { peakWpm: 80.1, longestSessionMinutes: 20 },
    })
  })

  it('reads this machine only for device_scope own', async () => {
    await getTypingSummary({ device_scope: 'own' }, testContext())
    expect(api.typingAnalyticsListItemsLocal).toHaveBeenCalled()
    expect(api.typingAnalyticsListItems).toBeUndefined()
    await expect(getTypingSummary({ device_scope: 'other' }, testContext())).rejects.toThrow('device_scope')
  })

  it('needs a uid when nothing is connected', async () => {
    await expect(getTypingSummary({}, testContext(null))).rejects.toThrow('uid is required')
    await expect(getTypingSummary({ uid: 'other' }, testContext(null))).resolves.toMatchObject({ uid: 'other' })
  })

  it('trends the WPM by day or week', async () => {
    const daily = await getWpmTrend({ range: '30d' }, testContext()) as { points: unknown[] }
    expect(daily.points).toHaveLength(5)
    const weekly = await getWpmTrend({ range: '30d', granularity: 'week' }, testContext()) as { points: { keystrokes: number }[] }
    expect(weekly.points.reduce((sum, p) => sum + p.keystrokes, 0)).toBe(10_000)
    await expect(getWpmTrend({ granularity: 'hour' }, testContext())).rejects.toThrow('granularity')
  })

  it('compares this week with the last', async () => {
    expect(await getWeeklyReport({}, testContext())).toMatchObject({
      current: { keystrokes: 6000, activeDays: 3 },
      previous: { keystrokes: 4000, activeDays: 2 },
      keystrokes: { trend: 'up', changePct: 50 },
    })
  })

  it('reports the streak against the saved goal', async () => {
    expect(await getStreakGoal({}, testContext())).toMatchObject({
      goal: { days: 2, keystrokes: 1000 },
      longestStreakDays: 3,
    })
    expect(api.typingAnalyticsListItemsLocal).toBeUndefined()
    expect(await getStreakGoal({ device_scope: 'own' }, testContext())).toMatchObject({ deviceScope: 'own' })
    expect(api.typingAnalyticsListItemsLocal).toHaveBeenCalled()
  })

  it('labels the typing profile', async () => {
    expect(await getTypingProfile({}, testContext())).toMatchObject({
      windowDays: 30,
      speed: { label: 'medium', wpm: 40 },
      sameFingerBigrams: { label: 'unknown' },
    })
  })

  it('gives the overall rollover ratio', async () => {
    expect(await getRollover({}, testContext())).toMatchObject({ rolloverRatio: 0.25, measuredMinutes: 1 })
  })
})

describe('key tools', () => {
  it('ranks keys per layer with their recorded keycodes', async () => {
    const result = await getKeyHeatmap({ limit: 1 }, testContext()) as {
      layers: { layer: number; total: number; keyCount: number; keys: { keycode: string; count: number }[] }[]
    }
    expect(result.layers[0]).toMatchObject({ layer: 0, total: 70, keyCount: 2, keys: [{ keycode: 'KC_A', count: 50 }] })
    expect(result.layers[1].keys[0].keycode).toBe('KC_1')
  })

  it('fails per-key tools without a recorded keymap', async () => {
    installApi({ typingAnalyticsGetKeymapSnapshotForRange: null })
    await expect(getKeyHeatmap({}, testContext())).rejects.toThrow('No keymap was recorded')
  })

  it('lists the most frequent and slowest bigrams with fingers', async () => {
    const result = await getBigramStats({}, testContext()) as {
      mostFrequent: { keys: string[]; fingers: unknown[] }[]
      slowest: { keys: string[]; avgIntervalMs: number }[]
    }
    expect(result.mostFrequent[0].keys).toEqual(['KC_A', 'KC_B'])
    expect(result.mostFrequent[0].fingers).toHaveLength(2)
    expect(result.slowest[0]).toMatchObject({ keys: ['KC_A', 'KC_A'], avgIntervalMs: 210.6 })
  })

  it('shares out fingers, hands and rows with the same-finger rate', async () => {
    const result = await getErgonomics({}, testContext()) as {
      keystrokes: number
      sameFingerBigrams: { count: number; bigrams: number }
      handShare: Record<string, number | null>
    }
    expect(result.keystrokes).toBe(140)
    expect(result.sameFingerBigrams).toMatchObject({ count: 25, bigrams: 65 })
    expect((result.handShare.left ?? 0) + (result.handShare.right ?? 0)).toBeCloseTo(1)
  })

  it('counts layer keystrokes and activations with names', async () => {
    expect(await getLayerUsage({}, testContext())).toMatchObject({
      layers: [
        { layer: 0, name: 'Base', keystrokes: 900, activations: 0 },
        { layer: 1, name: 'Num', keystrokes: 100, activations: 5 },
      ],
    })
  })

  it('estimates the tapping term on this machine only, with the caveat', async () => {
    const result = await getTappingTermAnalysis({ device_scope: 'all' }, testContext())
    expect(result).toMatchObject({
      deviceScope: 'own', caveat: TAPPING_TERM_CAVEAT, tapHoldKeys: 1, tapPresses: 15, holdPresses: 5,
      verdict: 'unknown', currentMs: 200, currentTermReported: false,
    })
    expect(api.typingAnalyticsListMatrixCellsLocal).toHaveBeenCalled()
    expect(api.typingAnalyticsListMatrixCells).toBeUndefined()
  })
})

describe('compare_layouts', () => {
  it('turns a candidate base layer into a layout where each character has one key', () => {
    const map = candidateLayoutMap(SNAPSHOT, [{ row: 0, col: 0, keycode: 'KC_B' }, { row: 0, col: 1, keycode: 'KC_A' }])
    expect(map.KC_A).toBe('b')
    expect(map.KC_B).toBe('a')
    expect(map.KC_C).toBe('c')
    expect(map.KC_Z).toBe('')
  })

  it('sends the current and candidate layouts and summarizes both', async () => {
    const swap = [{ row: 0, col: 0, keycode: 'KC_B' }, { row: 0, col: 1, keycode: 'KC_A' }]
    const result = await compareLayouts({ changes: swap }, testContext())
    expect(result).toMatchObject({
      current: { placedKeystrokes: 70, skipRate: 0, handBalance: { left: 0.7143, right: 0.2857 } },
      candidate: { placedKeystrokes: 60, skipRate: 0.1429, homeRowStay: 0.5 },
    })
    const options = api.typingAnalyticsGetLayoutComparisonForRange.mock.calls[0][4] as { targets: { id: string }[] }
    expect(options.targets.map((t) => t.id)).toEqual(['current', 'candidate'])
  })

  it('checks the changes', async () => {
    await expect(compareLayouts({}, testContext())).rejects.toThrow('changes must be')
    await expect(compareLayouts({ changes: [{ row: 9, col: 0, keycode: 'KC_A' }] }, testContext())).rejects.toThrow('matrix')
    await expect(compareLayouts({ changes: [{ row: 0, col: 0, keycode: 'NOPE' }] }, testContext())).rejects.toThrow('QMK id')
  })

  it('rejects candidates the layout map cannot represent, naming the positions', () => {
    const snapshot = { ...SNAPSHOT, keymap: [[['KC_A', 'KC_NO'], ['KC_A', 'KC_C']]] }
    expect(() => candidateLayoutMap(snapshot, [{ row: 0, col: 1, keycode: 'KC_D' }]))
      .toThrow('(0,1) records KC_NO')
    expect(() => candidateLayoutMap(snapshot, [{ row: 1, col: 0, keycode: 'KC_D' }]))
      .toThrow('(1,0) repeats KC_A, first at (0,0)')
    expect(() => candidateLayoutMap(snapshot, [{ row: 0, col: 0, keycode: 'KC_D' }]))
      .toThrow('(0,0) has KC_A, which is also at (1,0)')
    const unique = { ...SNAPSHOT, keymap: [[['KC_A', 'KC_B'], ['KC_E', 'KC_C']]] }
    expect(() => candidateLayoutMap(unique, [{ row: 0, col: 0, keycode: 'KC_C' }]))
      .toThrow('(0,0) and (1,1) both type "c"')
  })
})
