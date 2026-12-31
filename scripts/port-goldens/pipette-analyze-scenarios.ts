// SPDX-License-Identifier: GPL-2.0-or-later
// Analyze golden scenarios: seeded data and edge cases run through the
// wrapped modules, and the CSV and tick values recorded by hand.

import { createRequire } from 'node:module'
import { describe, it, expect } from 'vitest'
import { bucketMinuteStats, DAY_MS, MONTH_MS, pickBucketMs, snapBucketStartLocal, WEEK_MS } from '../../src/renderer/components/analyze/analyze-bucket'
import { buildHourOfDayWpm, buildWpmTimeSeriesSummary } from '../../src/renderer/components/analyze/analyze-wpm'
import { buildBksRateBuckets } from '../../src/renderer/components/analyze/analyze-error-proxy'
import { buildActivityGrid } from '../../src/renderer/components/analyze/analyze-activity'
import { toKeystrokesItems, toSessionsItems, toWpmItems } from '../../src/renderer/components/analyze/analyze-activity-format'
import { buildCalendarGrid } from '../../src/renderer/components/analyze/analyze-activity-calendar'
import { buildSessionHistogram } from '../../src/renderer/components/analyze/analyze-sessions'
import { buildIntervalHistogram, buildIntervalTimeSeriesSummary } from '../../src/renderer/components/analyze/analyze-histogram'
import { bucketRolloverMinutes, effectiveSamplingPeriod, overallRolloverRatio } from '../../src/renderer/components/analyze/analyze-rollover'
import { buildLearningCurve } from '../../src/renderer/components/analyze/analyze-ergonomics-curve'
import { aggregateErgonomics } from '../../src/renderer/components/analyze/analyze-ergonomics'
import * as streak from '../../src/renderer/components/analyze/analyze-streak-goal'
import { computeWeeklyReport } from '../../src/renderer/components/analyze/analyze-weekly-report'
import { classifyFatigue, profileWindow } from '../../src/renderer/components/analyze/analyze-typing-profile'
import { classifyTypist, typistHandIkisFromEntries, typistIkiFromEntries } from '../../src/renderer/components/analyze/analyze-typist-cluster'
import { aggregateFingerPairs, buildKeycodeFingerMap } from '../../src/renderer/components/analyze/analyze-bigram-finger'
import { aggregateBigramClasses } from '../../src/renderer/components/analyze/analyze-bigram-classes'
import { aggregateInWordBigramClasses, aggregateWordPosition } from '../../src/renderer/components/analyze/analyze-bigram-word-position'
import { bigramPairLabels } from '../../src/renderer/components/analyze/analyze-bigram-format'
import { aggregateKeyHeatmap } from '../../src/renderer/components/analyze/analyze-bigram-heatmap'
import { buildSnapshotQmkByCode } from '../../src/renderer/components/analyze/analyze-snapshot-codes'
import { analyzeTappingTerm } from '../../src/renderer/components/analyze/analyze-tapping-term'
import { selectTapHoldDurationCells, selectTapHoldMatrixCells, tapHoldPositionKeys } from '../../src/renderer/components/analyze/analyze-tapping-term-cells'
import { sumDurationTotals } from '../../src/renderer/components/analyze/analyze-duration'
import { aggregateLayerActivations, aggregateLayerKeystrokes, buildLayerBarsFromCounts } from '../../src/renderer/components/analyze/analyze-layer-usage'
import * as heatmap from '../../src/renderer/components/analyze/key-heatmap-helpers'
import { buildKeymapSnapshot } from '../../src/renderer/components/analyze/keymap-snapshot-builder'
import { clampRangeToBoundaries, getSnapshotBoundaries, rangeForSnapshot } from '../../src/renderer/components/analyze/clamp-range'
import { buildFilterConditionLabels } from '../../src/renderer/components/analyze/filter-labels'
import { CATEGORIES, formatLocalCompact, sanitizeKeyboardName, specificsFor, type AnalyzeExportContext } from '../../src/renderer/components/analyze/analyze-export-helpers'
import * as csv from '../../src/renderer/components/analyze/analyze-csv-builders'
import * as filters from '../../src/shared/types/analyze-filters'
import { chartSeriesColor, paletteColorFromIntensity } from '../../src/renderer/utils/chart-palette'
import { fingerColor } from '../../src/renderer/components/analyze/finger-colors'
import { recreateKeyboardKeycodes } from '../../src/shared/keycodes/keycodes'
import { DEFAULT_ANALYZE_FILTERS } from '../../src/renderer/hooks/useAnalyzeFilters'
import { FINGER_LIST, buildErgonomicsByPos } from '../../src/shared/kle/kle-ergonomics'
import * as data from './pipette-analyze-data'
import { record, encode, realT } from './pipette-analyze-recorder'

const load = createRequire(import.meta.url)
const rechartsRequire = createRequire(load.resolve('recharts'))

const t = realT as never
const FINGERS = { '1,3': 'right-thumb', '2,4': 'left-pinky', '0,0': 'left-index' } as const

describe('pipette-analyze scenarios', () => {
  it('records the local-time calculations in several zones', () => {
    const home = process.env.TZ
    for (const zone of data.ZONES) {
      process.env.TZ = zone
      const minutes = data.minuteRows()
      const daily = data.daily(minutes)
      const range = { fromMs: data.NOW_MS - 21 * DAY_MS, toMs: data.NOW_MS }
      const short = minutes.filter((r) => r.minuteMs > data.NOW_MS - 2 * DAY_MS)
      for (const bucket of [60_000 * 30, DAY_MS, DAY_MS * 3, WEEK_MS, MONTH_MS]) bucketMinuteStats(minutes.slice(0, 40), range, bucket)
      buildWpmTimeSeriesSummary({ rows: minutes, range, bucketMs: pickBucketMs(range), minActiveMs: 60_000 })
      buildHourOfDayWpm({ rows: minutes, range, minActiveMs: 30_000 })
      buildBksRateBuckets({ bksRows: data.bksRows(short), minuteRows: short, range, bucketMs: 3_600_000 * 6 })
      buildActivityGrid({ rows: minutes.slice(0, 60), range, minActiveMs: 30_000 })
      bucketRolloverMinutes(data.rolloverRows(short), { fromMs: data.NOW_MS - 2 * DAY_MS, toMs: data.NOW_MS }, 3_600_000 * 6)
      classifyFatigue(minutes, range)
      computeWeeklyReport(daily, streak.toLocalDate(data.NOW_MS))
      profileWindow(streak.toLocalDate(data.NOW_MS))
      for (const metric of ['keystrokes', 'wpm', 'sessions'] as const) {
        for (const normalization of ['absolute', 'shareOfWeekly', 'shareOfTotal'] as const) {
          if (metric === 'sessions' && normalization !== 'absolute') continue
          buildCalendarGrid({ daily, sessions: data.sessions(), dateFromIso: '2026-02-18', dateToIso: '2026-03-15', valueMetric: metric, normalization })
        }
      }
      for (const day of data.CHANGE_DAYS) {
        const date = streak.toLocalDate(day)
        for (const delta of [-1, 0, 1, 7]) streak.shiftLocalDate(date, delta)
        streak.daysBetween(date, streak.shiftLocalDate(date, 40))
        for (const bucket of [3_600_000 * 3, DAY_MS, WEEK_MS]) {
          snapBucketStartLocal(day, bucket)
          snapBucketStartLocal(day - 9 * 3_600_000, bucket)
        }
        buildCalendarGrid({ daily, sessions: [], dateFromIso: streak.shiftLocalDate(date, -3), dateToIso: streak.shiftLocalDate(date, 3), valueMetric: 'keystrokes', normalization: 'absolute' })
      }
      const map = streak.byDate(daily)
      const history = [{ days: 2, keystrokes: 100, effectiveFrom: new Date(data.NOW_MS - 9 * DAY_MS).toISOString() }]
      const goal = { days: 3, keystrokes: 300 }
      streak.calcLongestStreak(map, history, goal)
      streak.detectGoalAchievements(map, history, goal)
      for (const offset of [0, 1, 2]) streak.calcGoalCycleProgress(map, history, goal, streak.shiftLocalDate(streak.toLocalDate(data.NOW_MS), offset))
      streak.toLocalMonth(data.NOW_MS)
      formatLocalCompact(data.NOW_MS)
      buildLearningCurve({ rows: data.matrixByDay(), range: { fromMs: data.NOW_MS - 70 * DAY_MS, toMs: data.NOW_MS }, period: zone === 'UTC' ? 'month' : 'week', ergonomicsByPos: buildErgonomicsByPos(data.layout().keys), minSampleKeystrokes: 1000 })
    }
    process.env.TZ = home
  })

  it('records empty data, one key press and zero-length ranges', () => {
    const none = { fromMs: data.NOW_MS, toMs: data.NOW_MS }
    const all = { fromMs: 0, toMs: data.NOW_MS + DAY_MS }
    const one = { minuteMs: data.NOW_MS, keystrokes: 1, activeMs: 0, intervalMinMs: null, intervalP25Ms: null, intervalP50Ms: null, intervalP75Ms: null, intervalMaxMs: null }
    for (const [rows, range] of [[[], all], [[one], all], [[one], none], [data.minuteRows().slice(0, 5), none]] as const) {
      buildWpmTimeSeriesSummary({ rows, range, bucketMs: pickBucketMs(range), minActiveMs: 60_000 })
      buildHourOfDayWpm({ rows, range, minActiveMs: 0 })
      buildActivityGrid({ rows, range, minActiveMs: 0 })
      buildIntervalHistogram(rows, range)
      buildIntervalTimeSeriesSummary(rows, range)
      bucketMinuteStats(rows, range, 60_000)
      bucketMinuteStats(rows, range, 0)
      classifyFatigue(rows, range)
    }
    buildSessionHistogram([])
    buildSessionHistogram([{ id: 'a', startMs: 0, endMs: 0 }])
    overallRolloverRatio([])
    effectiveSamplingPeriod([])
    bucketRolloverMinutes([], none, 60_000)
    bucketRolloverMinutes([], all, 0)
    computeWeeklyReport([], '2026-03-15')
    buildCalendarGrid({ daily: [], sessions: [], dateFromIso: '2026-03-15', dateToIso: '2026-03-01', valueMetric: 'keystrokes', normalization: 'absolute' })
    buildCalendarGrid({ daily: [], sessions: [], dateFromIso: '2026-03-15', dateToIso: '2026-03-15', valueMetric: 'wpm', normalization: 'shareOfTotal' })
    aggregateErgonomics(new Map(), data.layout().keys)
    aggregateErgonomics(new Map([['0,0', { total: 1, tap: 1, hold: 0 }]]), [])
    typistIkiFromEntries([])
    classifyTypist({})
    aggregateKeyHeatmap([], 10)
    aggregateKeyHeatmap(data.bigrams(), 0)
    sumDurationTotals([])
    aggregateLayerKeystrokes([])
    buildLayerBarsFromCounts(new Map(), 0, [], (l) => `Layer ${l}`)
    heatmap.buildKeycodeSpeedMap([])
    heatmap.buildCellDurationStats([])
    getSnapshotBoundaries(5, [], 10)
    clampRangeToBoundaries(none, null)
    for (const metric of ['keystrokes', 'wpm'] as const) {
      const grid = buildActivityGrid({ rows: [], range: all, minActiveMs: 0 })
      if (metric === 'wpm') toWpmItems(grid.wpmSummary, t)
      else toKeystrokesItems(grid.keystrokesSummary, t)
    }
    toSessionsItems(buildSessionHistogram([]).summary)
  })

  it('records the stat card texts of seeded data', () => {
    const range = { fromMs: data.NOW_MS - 21 * DAY_MS, toMs: data.NOW_MS }
    const grid = buildActivityGrid({ rows: data.minuteRows(), range, minActiveMs: 60_000 })
    toKeystrokesItems(grid.keystrokesSummary, t)
    toWpmItems(grid.wpmSummary, t)
    toSessionsItems(buildSessionHistogram(data.sessions()).summary)
    const lengths = [['a'], ['a', 'b'], ['a', 'b', 'c']]
    for (const scope of ['own', 'all', { kind: 'hash', machineHash: 'abcdef0123456789' }, { kind: 'hash', machineHash: 'gone' }] as const) {
      for (const dimension of ['app', 'typingTest'] as const) {
        for (const names of [[], ...lengths]) {
          buildFilterConditionLabels(t, {
            keyboardName: names.length === 0 ? null : 'Corne', deviceScope: scope,
            deviceInfos: { own: { machineHash: '0123456789abcdef', osPlatform: 'linux', osRelease: '7.0' }, remotes: [{ machineHash: 'abcdef0123456789', osPlatform: '', osRelease: '' }] },
            filterDimension: dimension, appScopes: names, typingTestScopes: names, runLabels: names.slice(1), range,
          })
        }
      }
    }
    for (const name of ['', '___', 'Corne v3 (左手) 🎹', 'a--b__c', '_GPK60-63R_', '  ']) sanitizeKeyboardName(name)
    const ctx = {
      heatmap: DEFAULT_ANALYZE_FILTERS.heatmap,
      wpm: { granularity: 'auto', viewMode: 'timeSeries', minActiveMs: 60_000 },
      interval: { viewMode: 'timeSeries', granularity: 3_600_000 },
      activity: { metric: 'wpm', minActiveMs: 60_000 },
      layer: { baseLayer: 1 },
      bigrams: { gram: 2 },
      layoutComparison: { sourceLayoutId: 'qwerty', targetLayoutId: null },
      fingerOverrides: {},
    } as unknown as AnalyzeExportContext
    const contexts = [
      ctx,
      {
        ...ctx,
        wpm: { granularity: 12_345, viewMode: 'timeSeries', minActiveMs: 1 },
        interval: { viewMode: 'distribution', granularity: 'auto' },
        layoutComparison: { sourceLayoutId: 'dvorak', targetLayoutId: 'qwerty' },
        fingerOverrides: FINGERS,
      },
      { ...ctx, wpm: { granularity: 'auto', viewMode: 'timeOfDay', minActiveMs: 1 } },
    ] as AnalyzeExportContext[]
    for (const c of contexts) for (const category of CATEGORIES) specificsFor(category, c, t)
  })

  it('records the key calculations under both protocols', () => {
    recreateKeyboardKeycodes({ vialProtocol: 6, layers: 4, macroCount: 16, tapDanceCount: 4, customKeycodes: null, midi: '', supportedFeatures: new Set() })
    const entries = data.bigrams()
    for (const protocol of [6, 5, null]) {
      const snap = data.snapshot(protocol)
      const keys = data.layout().keys
      const fingers = buildKeycodeFingerMap(snap, keys, FINGERS, snap.vialProtocol)
      aggregateFingerPairs(entries, fingers)
      aggregateBigramClasses(entries, fingers)
      aggregateWordPosition(entries, snap.vialProtocol)
      aggregateInWordBigramClasses(entries, fingers, snap.vialProtocol)
      typistHandIkisFromEntries(entries, fingers, snap.vialProtocol)
      typistIkiFromEntries(entries)
      const byCode = buildSnapshotQmkByCode(snap, snap.vialProtocol)
      const ids = entries.slice(0, 20).map((e) => e.ngramId).concat(['4_5_6', 'bad', '4_', '1_2_3_4'])
      bigramPairLabels(ids, byCode, snap.vialProtocol)
      bigramPairLabels(ids, undefined, snap.vialProtocol)
      const tapHold = tapHoldPositionKeys(snap)
      selectTapHoldDurationCells(tapHold, data.durationCells().slice(0, 40))
      selectTapHoldMatrixCells(tapHold, data.matrixCells().slice(0, 40))
      const activations = data.matrixCells()
      aggregateLayerActivations(activations, snap)
      aggregateLayerActivations(activations, snap, { excludeLayer: 1 })

      const cells = data.matrixCells()
      const layerCells = new Map([0, 1, 2].map((l) => [l, data.heatmapByCell(cells, l)]))
      const layerKeycodes = new Map([0, 1, 2].map((l) => [l, heatmap.buildLayerKeycodes(snap, l)]))
      const positions = heatmap.layoutPositions(data.layout())
      const range = { fromMs: data.NOW_MS - 7 * DAY_MS, toMs: data.NOW_MS }
      for (const normalization of ['absolute', 'perHour', 'shareOfTotal'] as const) {
        for (const aggregate of ['cell', 'char'] as const) {
          heatmap.buildGroupRankings([0], layerCells, layerKeycodes, positions, range, normalization, aggregate, 'all', 10)
        }
        heatmap.sumAndNormalizeGroupCells([0, 2], layerCells, range, normalization)
      }
      for (const group of ['char', 'modifier', 'layerOp'] as const) {
        heatmap.buildGroupRankings([0, 1], layerCells, layerKeycodes, positions, range, 'absolute', 'cell', group, 30)
        heatmap.filterCellsByGroup(heatmap.sumAndNormalizeGroupCells([0], layerCells, range, 'absolute'), layerKeycodes.get(0)!.keycodes, group)
      }
      const speeds = heatmap.buildKeycodeSpeedMap(entries)
      const intensity = heatmap.normalizeAvgIntensity(speeds, (s) => s.avgIki)
      const durations = data.durationCells()
      const stats = heatmap.buildCellDurationStats(durations)
      const byCell = heatmap.normalizeAvgIntensity(stats, (s) => s.avgMs)
      for (const group of ['all', 'modifier'] as const) {
        for (const theme of ['light', 'dark'] as const) {
          heatmap.buildSpeedFillByPos(layerKeycodes.get(0)!, positions, intensity, group, theme, snap.vialProtocol)
          heatmap.buildDurationFillByPos(0, layerKeycodes.get(0)!, positions, byCell, group, theme)
        }
        heatmap.buildSpeedRanking(speeds, group, 20, snap.vialProtocol, byCode)
        heatmap.buildSpeedRanking(speeds, group, 20, snap.vialProtocol)
        heatmap.buildDurationRanking(durations, layerKeycodes, group, 20)
      }
    }
  })

  it('records the advisor, palette and builder values', () => {
    for (let i = 0; i < 60; i += 1) {
      const hist = [0, 1, 2, 3, 4, 5, 6, 7].map((b) => Math.floor(data.random() * [200, 900, 900, 600, 300, 80, 40, 10][b]) * (data.random() < 0.3 ? 0 : 1))
      analyzeTappingTerm(hist, [200, 180, 140, 175, 110, 230, 500, 40][i % 8])
    }
    for (const intensity of [0, 0.001, 0.0025, 0.01, 0.2, 0.5, 0.75, 1, 2, -1, Number.NaN]) {
      for (const theme of ['light', 'dark'] as const) paletteColorFromIntensity(intensity, theme)
    }
    for (const [i, n] of [[0, 1], [0, 5], [2, 5], [4, 5], [9, 5], [-1, 3], [1.7, 4], [0, 0]]) {
      for (const theme of ['light', 'dark'] as const) chartSeriesColor(i, n, theme)
    }
    for (const finger of FINGER_LIST) fingerColor(finger, 'dark')
    for (const vialProtocol of [5, 6]) {
      recreateKeyboardKeycodes({ vialProtocol, layers: 2, macroCount: 2, tapDanceCount: 1, customKeycodes: null, midi: '', supportedFeatures: new Set() })
      const map = new Map<string, number>()
      const codes = [0, 4, 44, 0x0204, vialProtocol === 6 ? 0x5220 : 0x5100, 0x4104, 0x7e00]
      for (let l = 0; l < 2; l += 1) for (let r = 0; r < 2; r += 1) for (let c = 0; c < 3; c += 1) map.set(`${l},${r},${c}`, codes[(l * 6 + r * 3 + c) % codes.length])
      const kb = { uid: '0x1234', definition: { name: 'Pad' }, layout: { keys: data.layout().keys.slice(0, 3) }, layers: 2, rows: 2, cols: 3, keymap: map, vialProtocol }
      buildKeymapSnapshot(kb as never, data.NOW_MS)
      buildKeymapSnapshot({ ...kb, uid: '0x0' } as never, data.NOW_MS)
      buildKeymapSnapshot({ ...kb, layers: 0 } as never, data.NOW_MS)
      buildKeymapSnapshot({ ...kb, layout: null } as never, data.NOW_MS)
    }
    const summaries = [30, 10, 20].map((savedAt) => ({ uid: 'u', machineHash: 'h', savedAt, layers: 1 })) as never
    for (const saved of [null, 10, 20, 30, 99]) {
      getSnapshotBoundaries(saved, summaries, 100)
      if (saved !== null) rangeForSnapshot(saved, summaries, 100)
    }
    for (const bounds of [{ lo: 10, hi: 20 }, { lo: 0, hi: 100 }]) for (const range of [{ fromMs: 0, toMs: 5 }, { fromMs: 12, toMs: 18 }, { fromMs: 15, toMs: 40 }]) clampRangeToBoundaries(range, bounds)
    for (const value of ['own', 'all', { kind: 'hash', machineHash: 'x' }, { kind: 'hash', machineHash: '' }, 'hash:x', 1, null]) filters.parseDeviceScope(value)
    for (const value of ['own', 'all', 'hash:abc', 'hash:', 'x']) filters.scopeFromSelectValue(value)
    for (const value of [null, [], ['own'], ['all', 'own'], ['own', 'own'], [{ kind: 'hash', machineHash: 'a' }, 'own']]) filters.normalizeDeviceScopes(value as never)
    filters.normalizeAppScopes([' a ', 'a', '', '  ', 1, 'b\u3000', '\ufeffc'])
  })

  it('records the tick values of the chart library', async () => {
    const nice = load('recharts/lib/util/scale/getNiceTickValues') as {
      getNiceTickValues: (d: number[], n: number, decimals: boolean) => number[]
      getTickValuesFixedDomain: (d: number[], n: number, decimals: boolean) => number[]
    }
    const domains: [number, number][] = [
      [0, 0], [0, 1], [0, 3], [0, 4], [0, 7], [0, 10], [0, 11], [0, 99], [0, 100], [0, 101], [0, 449], [0, 12345],
      [0, 0.3], [0, 0.0007], [0, 51.56], [0, 92.4], [-3, 7], [-37, 37], [-1, 1], [5, 5], [0.25, 0.25], [2.5, 2.5], [-4, -4],
      [1000, 1000], [data.NOW_MS - 21 * DAY_MS, data.NOW_MS], [data.NOW_MS, data.NOW_MS + 3_600_000], [data.NOW_MS, data.NOW_MS], [1, 2], [13, 997],
    ]
    for (let i = 0; i < 120; i += 1) {
      const scale = 10 ** Math.floor(data.random() * 7 - 2)
      const a = Math.round(data.random() * 1000) / 1000 * scale
      domains.push(i % 3 === 0 ? [a, a + data.random() * scale * 500] : [0, a])
    }
    for (const [min, max] of domains) {
      for (const decimals of [true, false]) {
        record('ticks', 'nice', encode([min, max, decimals]), nice.getNiceTickValues([min, max], 5, decimals), true)
        record('ticks', 'fixed', encode([min, max, decimals]), nice.getTickValuesFixedDomain([min, max], 5, decimals), true)
      }
    }
    const d3 = (await import(rechartsRequire.resolve('d3-scale'))) as { scaleLog: () => { domain: (d: number[]) => { ticks: (n: number) => number[] } } }
    const logs: [number, number][] = [[1, 1], [1, 10], [1, 100], [3, 40], [20, 30], [90, 2400], [1, 100000], [1, 10_000_000], [7, 7], [238, 239], [55, 20_000], [100, 300]]
    for (let i = 0; i < 80; i += 1) {
      const min = 1 + Math.floor(data.random() * 10 ** Math.floor(data.random() * 4))
      logs.push([min, min + Math.floor(data.random() * 10 ** Math.floor(data.random() * 6))])
    }
    for (const [min, max] of logs) record('ticks', 'log', encode([min, max]), d3.scaleLog().domain([min, max]).ticks(5), true)
    expect(logs.length).toBeGreaterThan(0)
  })

  it('records the CSV files', async () => {
    recreateKeyboardKeycodes({ vialProtocol: 6, layers: 4, macroCount: 16, tapDanceCount: 4, customKeycodes: null, midi: '', supportedFeatures: new Set() })
    const minutes = data.minuteRows()
    const cells = data.matrixCells()
    const range = { fromMs: data.NOW_MS - 21 * DAY_MS, toMs: data.NOW_MS }
    const comparison = {
      targets: [
        { layoutId: 'qwerty', totalEvents: 100, skippedEvents: 0, skipRate: 0, fingerLoad: { 'left-index': 0.25, 'right-pinky': 0.75 }, handBalance: { left: 0.25, right: 0.75 }, rowDist: { home: 0.6, top: 0.4 }, homeRowStay: 0.6, cellCounts: { '1,0': 60, '2,0': 40 } },
        { layoutId: 'colemak', totalEvents: 90, skippedEvents: 10, skipRate: 0.1, fingerLoad: { 'left-index': 0.5, 'right-pinky': 0.5 }, handBalance: { left: 0.5, right: 0.5 }, rowDist: { home: 0.7, top: 0.3 }, homeRowStay: 0.7, cellCounts: { '1,0': 30, '2,1': 60 } },
        { layoutId: 'empty', totalEvents: 0, skippedEvents: 0, skipRate: 0 },
      ],
    }
    const inputs = {
      minutes,
      bks: data.bksRows(minutes),
      daily: data.daily(minutes),
      sessions: data.sessions(),
      duration: data.durationCells(),
      cells,
      layerCells: [0, 1, 2].map((l) => data.heatmapByCell(cells, l)),
      bigrams: data.bigrams().slice(0, 60),
      trigrams: data.trigrams(),
      usage: [{ name: 'Code', keystrokes: 900, activeMs: 120_000 }, { name: '__unknown__', keystrokes: 1200, activeMs: 0 }, { name: '=evil, "app"', keystrokes: 5, activeMs: 60_000 }],
      wpm: [{ name: 'Code', keystrokes: 900, activeMs: 120_000 }, { name: '__unknown__', keystrokes: 1200, activeMs: 0 }],
      layerUsage: data.layerUsage(),
      layerNames: ['Base', '', 'Nav'],
      comparison,
      range,
    }
    ;(globalThis as unknown as { window: unknown }).window = {
      vialAPI: new Proxy({}, {
        get: (_, name: string) => async (...args: unknown[]) => {
          if (name.startsWith('typingAnalyticsListMinuteStats')) return inputs.minutes
          if (name.startsWith('typingAnalyticsListBksMinute')) return inputs.bks
          if (name.startsWith('typingAnalyticsListItems')) return inputs.daily
          if (name.startsWith('typingAnalyticsListSessions')) return inputs.sessions
          if (name === 'typingAnalyticsListDurationCells') return inputs.duration
          if (name.startsWith('typingAnalyticsListMatrixCells')) return inputs.cells
          if (name === 'typingAnalyticsGetMatrixHeatmapForRange') return inputs.layerCells[args[1] as number] ?? {}
          if (name === 'typingAnalyticsGetBigramAggregateForRange') {
            const gram = (args.find((a) => typeof a === 'object' && a !== null && 'limit' in a) as { gram?: number }).gram
            return { view: 'top', entries: gram === 3 ? inputs.trigrams : inputs.bigrams, truncated: false }
          }
          if (name === 'typingAnalyticsGetAppUsageForRange') return inputs.usage
          if (name === 'typingAnalyticsGetWpmByAppForRange') return inputs.wpm
          if (name.startsWith('typingAnalyticsListLayerUsage')) return inputs.layerUsage
          if (name === 'pipetteSettingsGet') return { layerNames: inputs.layerNames }
          if (name === 'typingAnalyticsGetLayoutComparisonForRange') return inputs.comparison
          if (name === 'keyLabelStoreGet') return { success: true, data: { data: { name: `Label ${String(args[0])}`, map: {} } } }
          throw new Error(`no answer for ${name}`)
        },
      }),
    }
    const scope = { uid: 'u', range, deviceScope: 'own' as const }
    const snap = data.snapshot(6)
    const out: Record<string, unknown> = {}
    out.summary = await csv.buildSummaryCsv(scope)
    for (const viewMode of ['timeSeries', 'timeOfDay'] as const) {
      out[`wpm-${viewMode}`] = await csv.buildWpmCsv({ ...scope, granularity: 'auto', viewMode, minActiveMs: 60_000 })
    }
    for (const viewMode of ['timeSeries', 'distribution'] as const) {
      out[`interval-${viewMode}`] = await csv.buildIntervalCsv({ ...scope, granularity: DAY_MS, viewMode })
    }
    out.duration = await csv.buildDurationDistributionCsv(scope)
    for (const metric of ['keystrokes', 'wpm', 'sessions'] as const) {
      out[`activity-${metric}`] = await csv.buildActivityCsv({ ...scope, metric, minActiveMs: 60_000 })
    }
    out.byApp = await csv.buildByAppCsv(scope)
    for (const [name, snapshot] of [['layer', snap], ['layerNoSnapshot', null]] as const) {
      out[name] = await csv.buildLayerCsv({ ...scope, snapshot, baseLayer: 0, t })
    }
    out.ergonomics = await csv.buildErgonomicsCsv({ ...scope, snapshot: snap, fingerOverrides: FINGERS, t })
    for (const [name, gram, snapshot] of [['bigrams', 2, snap], ['bigramsNoSnapshot', 2, null], ['bigramsNoProtocol', 2, data.snapshot(null)], ['trigrams', 3, snap]] as const) {
      out[name] = await csv.buildBigramsCsv({ ...scope, gram, snapshot, fingerOverrides: FINGERS })
    }
    out.comparison = await csv.buildLayoutComparisonCsv({ ...scope, sourceLayoutId: 'qwerty', targetLayoutId: 'colemak', fingerOverrides: {}, t })
    const heat = { ...DEFAULT_ANALYZE_FILTERS.heatmap, selectedLayers: [0, 1, 2], groups: [[0], [1, 2]] }
    out.heatmap = await csv.buildHeatmapCsv({ ...scope, snapshot: snap, heatmap: heat, t })
    out.heatmapChar = await csv.buildHeatmapCsv({ ...scope, snapshot: snap, heatmap: { ...heat, aggregateMode: 'char', normalization: 'shareOfTotal' }, t })
    record('view-csv', 'files', encode(inputs), out, true)
    delete (globalThis as unknown as { window?: unknown }).window
  })
})
