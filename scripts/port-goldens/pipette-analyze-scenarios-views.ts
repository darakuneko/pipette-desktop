// @vitest-environment jsdom
// SPDX-License-Identifier: GPL-2.0-or-later
// Renders the Analyze components on one seeded dataset and records what they
// hand to their charts, tables, cards and keyboards.

import { createElement, Fragment, type ReactNode } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { render, cleanup, waitFor, act } from '@testing-library/react'
import { describe, it, expect, vi } from 'vitest'

interface Captured { type: string; props: Record<string, unknown> }

const captured = vi.hoisted(() => ({ list: [] as { type: string; props: Record<string, unknown> }[] }))

vi.mock('recharts', async () => {
  const react = await import('react')
  const stub = (type: string) => (props: Record<string, unknown>) => {
    captured.list.push({ type, props })
    return react.createElement(react.Fragment, null, props.children as ReactNode)
  }
  return Object.fromEntries(['ResponsiveContainer', 'LineChart', 'BarChart', 'PieChart', 'CartesianGrid', 'XAxis', 'YAxis', 'Tooltip', 'Legend', 'Line', 'Bar', 'Pie', 'Cell', 'LabelList', 'ReferenceLine'].map((n) => [n, stub(n)]))
})
vi.mock('react-i18next', async () => {
  const recorder = await import('./pipette-analyze-recorder')
  return { useTranslation: () => ({ t: recorder.realT, i18n: { language: 'builtin:en' } }) }
})
vi.mock('../../src/renderer/hooks/useEffectiveTheme', () => ({ useEffectiveTheme: () => 'dark' }))
vi.mock('../../src/renderer/components/analyze/stat-card', async () => {
  const react = await import('react')
  return {
    AnalyzeStatGrid: (props: Record<string, unknown>) => {
      captured.list.push({ type: 'StatGrid', props })
      return react.createElement('div')
    },
  }
})
vi.mock('../../src/renderer/components/ui/Tooltip', async () => {
  const react = await import('react')
  return {
    Tooltip: (props: Record<string, unknown>) => {
      captured.list.push({ type: 'UITooltip', props })
      return react.createElement(react.Fragment, null, props.children as ReactNode)
    },
  }
})
vi.mock('../../src/renderer/hooks/useKeyLabels', () => {
  const metas = [{ id: 'colemak', name: 'Colemak' }, { id: 'qwerty', name: 'My QWERTY' }, { id: 'colemak', name: 'Again' }, { id: 'dvorak', name: 'Dvorak' }]
  return { useKeyLabels: () => ({ metas }) }
})
vi.mock('../../src/renderer/components/keyboard/KeyboardWidget', () => ({
  KeyboardWidget: (props: Record<string, unknown>) => {
    captured.list.push({ type: 'Keyboard', props })
    return null
  },
}))

import { WpmChart } from '../../src/renderer/components/analyze/WpmChart'
import { IntervalChart } from '../../src/renderer/components/analyze/IntervalChart'
import { ActivityChart } from '../../src/renderer/components/analyze/ActivityChart'
import { ErgonomicsChart } from '../../src/renderer/components/analyze/ErgonomicsChart'
import { LayerUsageChart } from '../../src/renderer/components/analyze/LayerUsageChart'
import { DurationSection } from '../../src/renderer/components/analyze/DurationSection'
import { RolloverSection } from '../../src/renderer/components/analyze/RolloverSection'
import { TappingTermCard } from '../../src/renderer/components/analyze/TappingTermCard'
import { BigramsChart } from '../../src/renderer/components/analyze/BigramsChart'
import { KeyHeatmapChart } from '../../src/renderer/components/analyze/KeyHeatmapChart'
import { LayoutComparisonMetricTable } from '../../src/renderer/components/analyze/LayoutComparisonMetricTable'
import { LayoutComparisonFingerDiff } from '../../src/renderer/components/analyze/LayoutComparisonFingerDiff'
import { LayoutComparisonHeatmapDiff } from '../../src/renderer/components/analyze/LayoutComparisonHeatmapDiff'
import { WpmByAppChart } from '../../src/renderer/components/analyze/WpmByAppChart'
import { AppUsageChart } from '../../src/renderer/components/analyze/AppUsageChart'
import { TodaySummaryCard } from '../../src/renderer/components/analyze/TodaySummaryCard'
import { WeeklyReportCard } from '../../src/renderer/components/analyze/WeeklyReportCard'
import { StreakGoalCard } from '../../src/renderer/components/analyze/StreakGoalCard'
import { GoalAchievementsModal } from '../../src/renderer/components/analyze/GoalAchievementsModal'
import { TypingProfileCard } from '../../src/renderer/components/analyze/TypingProfileCard'
import { byDate, detectGoalAchievements, toLocalDate } from '../../src/renderer/components/analyze/analyze-streak-goal'
import { recreateKeyboardKeycodes } from '../../src/shared/keycodes/keycodes'
import { FingerAssignmentModal } from '../../src/renderer/components/analyze/FingerAssignmentModal'
import { LayoutComparisonSelector } from '../../src/renderer/components/analyze/LayoutComparisonSelector'
import { AnalyzeExportModal } from '../../src/renderer/components/analyze/AnalyzeExportModal'
import { fireEvent } from '@testing-library/react'
import { DEFAULT_ANALYZE_FILTERS } from '../../src/renderer/hooks/useAnalyzeFilters'
import * as data from './pipette-analyze-data'
import { record, encode } from './pipette-analyze-recorder'

/** The text of rendered markup, a line per block. */
function textOf(node: ReactNode): string {
  if (node === undefined || node === null || node === false) return ''
  if (typeof node === 'string' || typeof node === 'number') return String(node)
  const markup = renderToStaticMarkup(createElement(Fragment, null, node))
  return markup
    .replace(/<br\/?>/g, '\n').replace(/<\/div>/g, '\n').replace(/<[^>]+>/g, '')
    .replace(/&#x27;/g, "'").replace(/&quot;/g, '"').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&amp;/g, '&')
    .replace(/\n+$/, '')
}

function items(): unknown[] {
  return captured.list.filter((c) => c.type === 'StatGrid').map((c) =>
    (c.props.items as Record<string, unknown>[]).map((item) => {
      const value = textOf(item.value as ReactNode)
      const context = item.context === undefined || item.context === null ? null : textOf(item.context as ReactNode)
      return {
        labelKey: item.labelKey,
        value: item.labelKey === 'analyze.streakGoal.goalLabel' ? '' : value,
        unit: item.unit ?? null,
        context,
        descriptionKey: item.descriptionKey ?? null,
        descriptionParams: Object.entries((item.descriptionParams ?? {}) as Record<string, unknown>).map(([k, v]) => [k, String(v)]),
      }
    }))
}

type Row = Record<string, unknown>

/** What a chart draws from: its data, and each row's tooltip. */
function charts(): unknown[] {
  const out: { data: Row[]; parts: Captured[] }[] = []
  for (const c of captured.list) {
    if (c.type === 'LineChart' || c.type === 'BarChart' || c.type === 'Pie') out.push({ data: c.props.data as Row[], parts: [] })
    else if (c.type !== 'StatGrid' && c.type !== 'UITooltip' && c.type !== 'Keyboard' && out.length > 0) out[out.length - 1].parts.push(c)
  }
  return out.map(({ data: rows, parts }) => {
    const keys = parts.filter((p) => (p.type === 'Line' || p.type === 'Bar') && p.props.hide !== true).map((p) => p.props.dataKey as string)
    const tooltip = parts.find((p) => p.type === 'Tooltip')?.props ?? {}
    const x = parts.find((p) => p.type === 'XAxis')?.props ?? {}
    const tooltips = rows.map((row, index) => {
      const label = row[(x.dataKey as string) ?? 'name'] ?? row.label
      if (typeof tooltip.content === 'function') {
        const node = (tooltip.content as (p: unknown) => ReactNode)({ active: true, payload: keys.length === 0 ? [{ payload: row, value: row.value }] : keys.map((k) => ({ payload: row, value: row[k], dataKey: k })), label: row.label ?? row.name })
        return textOf(node)
      }
      // The default layout heads a tooltip with the category, as is unless a
      // formatter says otherwise.
      const header = typeof tooltip.labelFormatter === 'function'
        ? textOf((tooltip.labelFormatter as (v: unknown) => ReactNode)(label)) || null
        : label === undefined ? null : String(label)
      const lines = keys.map((k) => {
        if (typeof tooltip.formatter !== 'function') return `${String(row[k])}`
        const result = (tooltip.formatter as (v: unknown, n: unknown, i: unknown, index: number) => unknown)(row[k], k, { payload: row, dataKey: k }, index)
        if (Array.isArray(result)) return `${textOf(result[1] as ReactNode)}: ${textOf(result[0] as ReactNode)}`
        return textOf(result as ReactNode)
      })
      return { header, lines: keys.map((k, i) => [k, row[k] ?? null, lines[i]]) }
    })
    const tickLabels = parts.filter((p) => p.type === 'XAxis' || p.type === 'YAxis').map((p) => {
      const format = p.props.tickFormatter as ((v: number) => string) | undefined
      if (format === undefined) return null
      return [0, 1, 0.5, -3, 12.5, 250, 1234.5, data.NOW_MS].map((v) => [v, format(v)])
    })
    return {
      data: rows,
      tooltips,
      tickLabels,
      referenceLines: parts.filter((p) => p.type === 'ReferenceLine').map((p) => ({ y: p.props.y, label: (p.props.label as { value?: string } | undefined)?.value ?? null })),
      fills: parts.filter((p) => p.type === 'Cell').map((p) => p.props.fill),
    }
  })
}

function tables(container: HTMLElement): string[][] {
  return [...container.querySelectorAll('tr')].map((tr) => [...tr.querySelectorAll('th,td')].map((c) => c.textContent ?? ''))
}

function uiTooltips(): unknown[] {
  return captured.list.filter((c) => c.type === 'UITooltip').map((c) => c.props.content)
}

async function draw(element: () => ReactNode): Promise<HTMLElement> {
  cleanup()
  const view = render(createElement(Fragment, null, element()))
  for (let i = 0; i < 4; i += 1) await act(async () => { await new Promise((resolve) => setTimeout(resolve, 5)) })
  await waitFor(() => expect(view.container.querySelector('[data-testid$="-loading"]')).toBeNull())
  captured.list.length = 0
  view.rerender(createElement(Fragment, null, element()))
  return view.container
}

describe('pipette-analyze views', () => {
  it('records what each view draws', async () => {
    recreateKeyboardKeycodes({ vialProtocol: 6, layers: 4, macroCount: 16, tapDanceCount: 4, customKeycodes: null, midi: '', supportedFeatures: new Set() })
    vi.useFakeTimers({ toFake: ['Date'], now: data.NOW_MS })
    const minutes = data.minuteRows()
    const cells = data.matrixCells()
    const range = { fromMs: data.NOW_MS - 21 * data.DAY_MS, toMs: data.NOW_MS }
    const comparison = [
      { layoutId: 'qwerty', totalEvents: 100, skippedEvents: 0, skipRate: 0, fingerLoad: { 'left-index': 0.25, 'right-pinky': 0.75 }, handBalance: { left: 0.25, right: 0.75 }, rowDist: { home: 0.6, top: 0.4 }, homeRowStay: 0.6, cellCounts: { '1,0': 60, '2,0': 40 } },
      { layoutId: 'colemak', totalEvents: 90, skippedEvents: 10, skipRate: 0.1, fingerLoad: { 'left-index': 0.5, 'right-pinky': 0.4999999 }, handBalance: { left: 0.5, right: 0.5 }, rowDist: { home: 0.7, top: 0.3 }, homeRowStay: 0.7, cellCounts: { '1,0': 30, '2,1': 60 } },
      { layoutId: 'empty', totalEvents: 0, skippedEvents: 0, skipRate: 0 },
    ]
    const dailyRows = data.daily(minutes)
    const results = [
      { date: '2026-03-10T01:00:00.000Z', wpm: 60, accuracy: 97, wordCount: 25, correctChars: 250, incorrectChars: 5, durationSeconds: 47, runId: 'r1', mode: 'words', language: 'english', kspcKeystrokes: 130, kspcChars: 100, errorSubstitutions: 3, errorOmissions: 1, errorInsertions: 1, errorTargetChars: 200 },
      { date: '2026-03-12T01:00:00.000Z', wpm: 62, accuracy: 96, wordCount: 25, correctChars: 250, incorrectChars: 5, durationSeconds: 45, runId: 'r2', mode: 'time', language: 'english', kspcKeystrokes: 115, kspcChars: 100 },
      { date: '2026-03-13T01:00:00.000Z', wpm: 40, accuracy: 90, wordCount: 25, correctChars: 250, incorrectChars: 5, durationSeconds: 45, mode: 'words', language: 'japanese', romajiInput: true, kspcKeystrokes: 500, kspcChars: 100 },
      { date: '2025-01-01T00:00:00.000Z', wpm: 40, accuracy: 90, wordCount: 25, correctChars: 250, incorrectChars: 5, durationSeconds: 45, kspcKeystrokes: 500, kspcChars: 100 },
    ]
    const goals = { goalDays: 3, goalKeystrokes: 300, goalHistory: [{ days: 2, keystrokes: 100, effectiveFrom: new Date(data.NOW_MS - 9 * data.DAY_MS).toISOString() }] }
    const dataset = {
      now: data.NOW_MS,
      range,
      minutes,
      bks: data.bksRows(minutes),
      rollover: data.rolloverRows(minutes),
      peaks: data.peaks(),
      sessions: data.sessions(),
      daily: dailyRows,
      cells,
      byDay: data.matrixByDay(),
      layerCells: [0, 1, 2].map((l) => data.heatmapByCell(cells, l)),
      layerUsage: data.layerUsage(),
      layerNames: ['Base', '', ' Nav '],
      duration: data.durationCells(),
      bigrams: data.bigrams(),
      usage: [{ name: 'Code', keystrokes: 9000, activeMs: 1_200_000 }, { name: 'Term', keystrokes: 2000, activeMs: 100_000 }, { name: '__unknown__', keystrokes: 1200, activeMs: 0 }, { name: 'tiny', keystrokes: 3, activeMs: 100 }, { name: 'small', keystrokes: 90, activeMs: 100_000 }],
      snapshot: data.snapshot(6),
      comparison,
      results,
      goals,
      fingers: { '1,3': 'right-thumb', '2,4': 'left-pinky' },
    }
    record('view-data', 'dataset', null, encode(dataset), true)

    let api = dataset
    Object.defineProperty(window, 'vialAPI', {
      configurable: true,
      value: new Proxy({}, {
        get: (_, name: string) => {
          if (name === 'syncOnUnitApplied') return () => () => {}
          return async (...args: unknown[]) => {
            if (name.startsWith('typingAnalyticsListMinuteStats')) return api.minutes
            if (name.startsWith('typingAnalyticsListBksMinute')) return api.bks
            if (name.startsWith('typingAnalyticsGetPeakRecords')) return api.peaks
            if (name === 'typingAnalyticsListRolloverMinutes') return api.rollover
            if (name.startsWith('typingAnalyticsListItems')) return api.daily
            if (name.startsWith('typingAnalyticsListSessions')) return api.sessions
            if (name.startsWith('typingAnalyticsListMatrixCellsByDay')) return api.byDay
            if (name.startsWith('typingAnalyticsListMatrixCells')) return api.cells
            if (name === 'typingAnalyticsGetMatrixHeatmapForRange') return api.layerCells[args[1] as number] ?? {}
            if (name.startsWith('typingAnalyticsListLayerUsage')) return api.layerUsage
            if (name === 'typingAnalyticsListDurationCells') return api.duration
            if (name === 'typingAnalyticsGetBigramAggregateForRange') return { view: 'top', entries: api.bigrams, truncated: false }
            if (name === 'typingAnalyticsGetAppUsageForRange' || name === 'typingAnalyticsGetWpmByAppForRange' || name === 'typingAnalyticsListAppsForRange') return api.usage
            if (name === 'pipetteSettingsGet') return { layerNames: api.layerNames, analyze: api.goals }
            throw new Error(`no answer for ${name}`)
          }
        },
      }),
    })

    const common = { uid: 'u', range, deviceScopes: ['own'] as const, appScopes: [] as string[], typingTestScopes: [] as string[], runIdScopes: [] as string[] }
    const snapshot = data.snapshot(6)
    const view = async (name: string, params: unknown, element: () => ReactNode, extra?: (c: HTMLElement) => unknown): Promise<void> => {
      const container = await draw(element)
      const output: Record<string, unknown> = { items: items(), charts: charts() }
      if (extra !== undefined) output.extra = extra(container)
      record('view', name, encode(params), encode(output), true)
    }

    for (const viewMode of ['timeSeries', 'timeOfDay'] as const) {
      for (const granularity of ['auto', data.DAY_MS] as const) {
        if (viewMode === 'timeOfDay' && granularity !== 'auto') continue
        const params = { viewMode, granularity, minActiveMs: 60_000, showBenchmark: true }
        await view('wpm', params, () => createElement(WpmChart, { ...common, ...params }))
      }
    }
    for (const viewMode of ['timeSeries', 'distribution'] as const) {
      for (const unit of ['sec', 'ms'] as const) {
        const params = { viewMode, unit, granularity: 'auto' as const, showBenchmark: true }
        await view('interval', params, () => createElement(IntervalChart, { ...common, ...params }))
      }
    }
    const calendarFilter = { normalization: 'absolute' as const, monthsToShow: 3 as const, endMonthIso: '2026-03' }
    const activity = { ...common, deviceScope: 'own' as const, minActiveMs: 60_000, calendarFilter, nowMs: data.NOW_MS, onShiftCalendarMonth: () => {} }
    for (const metric of ['keystrokes', 'wpm'] as const) {
      await view('activity-grid', { metric, minActiveMs: 60_000 }, () => createElement(ActivityChart, { ...activity, metric, view: 'grid' }), (c) => ({
        titles: uiTooltips(),
        cells: [...c.querySelectorAll('div.rounded-sm[aria-hidden="true"]')].map((d) => {
          const style = (d as HTMLElement).style
          return [style.backgroundColor, style.opacity, style.filter]
        }),
        legend: c.querySelector('[data-testid="analyze-activity-chart"] > div:nth-child(2)')?.textContent,
      }))
    }
    await view('activity-sessions', {}, () => createElement(ActivityChart, { ...activity, metric: 'sessions', view: 'grid' }))
    for (const metric of ['keystrokes', 'wpm', 'sessions'] as const) {
      for (const [monthsToShow, endMonthIso, normalization] of [[1, '2026-03', 'absolute'], [3, '2026-03', 'shareOfWeekly'], [6, '2026-02', 'shareOfTotal'], [12, 'bad', 'absolute']] as const) {
        const params = { metric, calendarFilter: { normalization, monthsToShow, endMonthIso } }
        await view('calendar', params, () => createElement(ActivityChart, { ...activity, ...params, view: 'calendar' }), (c) => ({
          titles: uiTooltips(),
          months: [...c.querySelectorAll('[aria-hidden="true"] > span')].map((s) => [s.textContent, (s as HTMLElement).style.gridColumn]),
          opacities: [...c.querySelectorAll('[role="gridcell"] > div')].map((d) => (d as HTMLElement).style.opacity),
          previousDisabled: (c.querySelector('[data-testid="analyze-activity-calendar-prev"]') as HTMLButtonElement).disabled,
          nextDisabled: (c.querySelector('[data-testid="analyze-activity-calendar-next"]') as HTMLButtonElement).disabled,
          legend: c.querySelector('[data-testid="analyze-activity-calendar"] > div:nth-child(2)')?.textContent,
        }))
      }
    }
    const fingers = dataset.fingers as never
    await view('ergonomics', {}, () => createElement(ErgonomicsChart, { ...common, snapshot, fingerOverrides: fingers }), () => null)
    for (const period of ['week', 'month'] as const) {
      const long = { ...common, range: { fromMs: data.NOW_MS - 80 * data.DAY_MS, toMs: data.NOW_MS } }
      await view('learning', { period }, () => createElement(ErgonomicsChart, { ...long, snapshot, viewMode: 'learning', period, learningMinSampleKeystrokes: 1000 }), (c) => ({
        cards: [...c.querySelectorAll('.grid > div')].map((d) => [...d.children].map((s) => s.textContent)),
      }))
    }
    for (const viewMode of ['keystrokes', 'activations'] as const) {
      await view('layer', { viewMode, baseLayer: 0 }, () => createElement(LayerUsageChart, { ...common, snapshot, viewMode, baseLayer: 0 }), (c) => ({
        height: [...c.querySelectorAll('div[style*="height"]')].map((d) => (d as HTMLElement).style.height),
      }))
    }
    await view('duration', {}, () => createElement(DurationSection, common))
    for (const granularity of ['auto', data.DAY_MS * 7] as const) {
      await view('rollover', { granularity }, () => createElement(RolloverSection, { ...common, granularity, showBenchmark: true }))
    }
    for (const term of [{ termMs: 200, reported: true }, { termMs: 280, reported: false }, { termMs: 40, reported: false }]) {
      await view('tapping-term', term, () => createElement(TappingTermCard, { ...common, snapshot, snapshotLoading: false, connectedTappingTerm: { uid: 'u', ...term } }), (c) => ({
        text: [...c.querySelectorAll('p')].map((p) => p.textContent),
      }))
    }
    for (const gram of [2] as const) {
      for (const [threshold, snap] of [[0, true], [150, true], [0, false]] as const) {
        const params = { topLimit: 10, slowLimit: 20, fingerLimit: 10, pairIntervalThresholdMs: threshold, gram, hasSnapshot: snap }
        const noop = () => {}
        await view('bigrams', params, () => createElement(BigramsChart, { ...common, ...params, snapshot: snap ? snapshot : null, fingerOverrides: fingers, onTopLimitChange: noop, onSlowLimitChange: noop, onFingerLimitChange: noop, onPairIntervalThresholdChange: noop, onGramChange: noop }), (c) => ({
          tables: tables(c),
          notes: [...c.querySelectorAll('[data-testid="analyze-bigrams-classes-coverage"], [data-testid="analyze-bigrams-classes-excluded-note"], [data-testid="analyze-bigrams-classes-delta"] > span')].map((e) => e.textContent),
        }))
      }
    }
    for (const mode of ['count', 'speed', 'duration'] as const) {
      for (const [normalization, aggregateMode, keyGroupFilter] of [['absolute', 'cell', 'all'], ['shareOfTotal', 'char', 'all'], ['perHour', 'cell', 'char']] as const) {
        const heat = { selectedLayers: [0, 1], groups: [[0, 1]], frequentUsedN: 20, aggregateMode, normalization, keyGroupFilter, mode }
        await view('heatmap', heat, () => createElement(KeyHeatmapChart, { ...common, deviceScope: 'own', snapshot, heatmap: heat, onHeatmapChange: () => {} }), (c) => ({
          ranking: [...c.querySelectorAll('[data-testid$="-ranking"] .grid')].map((row) => [...row.children].map((s) => s.textContent)),
          keyboards: captured.list.filter((k) => k.type === 'Keyboard').map((k) => ({
            keyColors: k.props.keyColors === undefined ? null : [...(k.props.keyColors as Map<string, string>)],
            cells: k.props.heatmapCells === undefined ? null : [...(k.props.heatmapCells as Map<string, unknown>)],
            maxTotal: k.props.heatmapMaxTotal,
            maxTap: k.props.heatmapMaxTap,
          })),
        }))
      }
    }
    await view('comparison', {}, () => createElement(Fragment, null,
      createElement(LayoutComparisonMetricTable, { columnLabels: ['Current', 'Colemak', 'empty'], targets: comparison as never }),
      createElement(LayoutComparisonFingerDiff, { current: comparison[0] as never, target: comparison[1] as never, targetLabel: 'Colemak' }),
      createElement(LayoutComparisonHeatmapDiff, { current: comparison[0] as never, target: comparison[1] as never, kleKeys: data.layout().keys, targetLabel: 'Colemak' }),
    ), (c) => ({
      tables: tables(c),
      colors: captured.list.filter((k) => k.type === 'Keyboard').map((k) => [...((k.props.keyColors as Map<string, string> | undefined) ?? new Map())]),
    }))
    await view('by-app', {}, () => createElement(WpmByAppChart, common))
    await view('app-usage', {}, () => createElement(AppUsageChart, common))

    const today = toLocalDate(data.NOW_MS)
    for (const [index, day] of [today, '2026-03-02', '2030-01-01'].entries()) {
      await view('today', { today: day, index }, () => createElement(TodaySummaryCard, { daily: dailyRows, today: day }))
      await view('weekly', { today: day, index }, () => createElement(WeeklyReportCard, { daily: dailyRows, today: day }))
      await view('streak', { today: day, index }, () => createElement(StreakGoalCard, { uid: 'u', daily: dailyRows, today: day }))
    }
    const achievements = detectGoalAchievements(byDate(dailyRows), goals.goalHistory, { days: 3, keystrokes: 300 })
    await view('achievements', {}, () => createElement(GoalAchievementsModal, { isOpen: true, onClose: () => {}, achievements }), (c) => ({ tables: tables(c) }))
    for (const [typingTestScopes, runIdScopes, snap, day] of [[[], [], true, today], [['words (english)'], [], true, today], [[], ['r2'], false, today], [[], [], false, '2030-01-01']] as const) {
      const params = { typingTestScopes: [...typingTestScopes], runIdScopes: [...runIdScopes], hasSnapshot: snap, today: day }
      await view('profile', params, () => createElement(TypingProfileCard, { uid: 'u', deviceScope: 'own', appScopes: [], typingTestScopes: params.typingTestScopes, runIdScopes: params.runIdScopes, daily: dailyRows, today: day, snapshot: snap ? snapshot : null, fingerOverrides: fingers, typingTestResults: results as never }))
    }

    cleanup()
    captured.list.length = 0
    render(createElement(FingerAssignmentModal, { isOpen: true, onClose: () => {}, snapshot, assignments: fingers, onSave: () => {} }))
    const board = captured.list.filter((k) => k.type === 'Keyboard').at(-1)!.props
    record('dialogs', 'finger-keys', encode(dataset.fingers), encode({
      labels: [...(board.labelOverrides as Map<string, { outer: string }>)].map(([pos, l]) => [pos, l.outer]),
      colors: [...(board.keyColors as Map<string, string>)],
    }), true)

    for (const sourceLayoutId of ['qwerty', 'colemak', 'gone', '']) {
      cleanup()
      const view = render(createElement(LayoutComparisonSelector, { sourceLayoutId, targetLayoutId: null, onSourceChange: () => {}, onTargetChange: () => {} }))
      const options = [...view.container.querySelectorAll('select')].map((sel) => [...sel.querySelectorAll('option')].map((o) => [o.value, o.textContent]))
      record('dialogs', 'selector-options', encode([sourceLayoutId]), encode(options[0]), true)
    }

    const appRows = [['Code', 'Term', '__unknown__', 'Web'], ['Code'], []]
    for (const names of appRows) {
      for (const sourceLayoutId of ['qwerty', 'gone']) {
        cleanup()
        api = { ...dataset, usage: names.map((name) => ({ name, keystrokes: 1, activeMs: 1 })) }
        const ctx = {
          uid: 'u', keyboardName: 'Pad', machineHashOrAll: 'own', range, deviceScope: 'own', appScopes: [], typingTestScopes: [], runIdScopes: [], snapshot,
          heatmap: DEFAULT_ANALYZE_FILTERS.heatmap, wpm: { granularity: 'auto', viewMode: 'timeSeries', minActiveMs: 60_000 },
          interval: { viewMode: 'timeSeries', granularity: 'auto' }, activity: { metric: 'wpm', minActiveMs: 60_000 }, layer: { baseLayer: 0 }, bigrams: { gram: 2 },
          layoutComparison: { sourceLayoutId, targetLayoutId: null }, fingerOverrides: {},
          conditions: { device: 'd', keymap: 'k', range: 'r', app: 'a' },
        }
        render(createElement(AnalyzeExportModal, { isOpen: true, onClose: () => {}, ctx: ctx as never, mode: 'upload', upload: { onConfirm: async () => {} } as never }))
        await act(async () => { await new Promise((resolve) => setTimeout(resolve, 20)) })
        const triggers = () => [...document.body.querySelectorAll('button[aria-haspopup="listbox"]')] as HTMLButtonElement[]
        const texts = () => triggers().map((b) => b.textContent)
        const seen: { selected: string[]; texts: (string | null)[] }[] = [{ selected: [], texts: texts() }]
        fireEvent.click(triggers()[0])
        const boxes = [...document.body.querySelectorAll('[role="listbox"] label')] as HTMLLabelElement[]
        const options = boxes.map((b) => b.textContent)
        const selected: string[] = []
        for (const box of boxes.slice(0, 3)) {
          fireEvent.click(box.querySelector('input')!)
          selected.push(box.textContent ?? '')
          seen.push({ selected: [...selected], texts: texts() })
        }
        fireEvent.click(triggers()[0])
        const apps: { selected: string[]; text: string | null }[] = []
        if (triggers().length > 1) {
          fireEvent.click(triggers()[1])
          const offered = names.filter((n) => n !== '__unknown__')
          apps.push({ selected: offered, text: texts()[1] })
          let chosen = [...offered]
          for (const name of offered) {
            const box = [...document.body.querySelectorAll('[role="listbox"] label')].find((l) => l.textContent === name)!
            fireEvent.click(box.querySelector('input')!)
            chosen = chosen.filter((n) => n !== name)
            apps.push({ selected: [...chosen], text: texts()[1] })
          }
        }
        record('dialogs', 'export-buttons', encode([sourceLayoutId, names]), encode({ options, seen, apps }), true)
      }
    }

    for (const [text, min] of [['3', 1], [' 12abc', 1], ['+7', 1], ['-3', 1], ['0', 1], ['', 1], ['abc', 1], ['1e9', 1], ['3.9', 1], ['\u00a0 250 ', 100], ['99', 100]] as const) {
      const parsed = Number.parseInt(text, 10)
      record('dialogs', 'goal-input', encode([text, min]), Number.isFinite(parsed) && parsed >= min ? parsed : null, true)
    }

    api = { ...dataset, minutes: [], bks: [], rollover: [], sessions: [], daily: [], cells: [], byDay: [], layerCells: [], layerUsage: [], duration: [], bigrams: [], usage: [], peaks: { peakWpm: null, lowestWpm: null, peakKeystrokesPerMin: null, peakKeystrokesPerDay: null, longestSession: null } }
    await view('empty-duration', {}, () => createElement(DurationSection, common))
    await view('empty-weekly', {}, () => createElement(WeeklyReportCard, { daily: [], today }))
    await view('empty-today', {}, () => createElement(TodaySummaryCard, { daily: [], today }))
    await view('empty-profile', {}, () => createElement(TypingProfileCard, { uid: 'u', deviceScope: 'own', appScopes: [], typingTestScopes: [], runIdScopes: [], daily: [], today, snapshot: null, fingerOverrides: {}, typingTestResults: [] }))
    await view('empty-rollover', {}, () => createElement(RolloverSection, { ...common, granularity: 'auto', showBenchmark: false }))
    cleanup()
    vi.useRealTimers()
  }, 60_000)
})
