// @vitest-environment jsdom
// SPDX-License-Identifier: GPL-2.0-or-later
// The values that sit exactly on a threshold, and the recorded side of the
// learning curve's first day.

import { createElement, Fragment, type ReactNode } from 'react'
import { render, cleanup, act } from '@testing-library/react'
import { describe, it, expect, vi } from 'vitest'

const captured = vi.hoisted(() => ({ pie: [] as { name: string; value: number }[], range: null as unknown, items: [] as { labelKey: string; value: unknown; context: unknown }[] }))

vi.mock('react-i18next', async () => {
  const recorder = await import('./pipette-analyze-recorder')
  return { useTranslation: () => ({ t: recorder.realT, i18n: { language: 'builtin:en' } }) }
})
vi.mock('recharts', async () => {
  const react = await import('react')
  const stub = (name: string) => (props: { children?: ReactNode; data?: never }) => {
    if (name === 'Pie') captured.pie = props.data as never
    return react.createElement(react.Fragment, null, props.children)
  }
  return Object.fromEntries(['ResponsiveContainer', 'PieChart', 'Pie', 'Cell', 'Tooltip', 'Legend', 'LabelList'].map((n) => [n, stub(n)]))
})
vi.mock('../../src/renderer/components/analyze/stat-card', async () => {
  const react = await import('react')
  return {
    AnalyzeStatGrid: (props: { items: typeof captured.items }) => {
      captured.items = props.items
      return react.createElement('div')
    },
  }
})
vi.mock('../../src/renderer/components/analyze/AnalyzePaneModals', () => ({
  AnalyzePaneModals: (props: { range: unknown }) => {
    captured.range = props.range
    return null
  },
}))

import { computeWeeklyReport } from '../../src/renderer/components/analyze/analyze-weekly-report'
import { classifyFatigue, classifySfbFromPairs } from '../../src/renderer/components/analyze/analyze-typing-profile'
import { analyzeTappingTerm } from '../../src/renderer/components/analyze/analyze-tapping-term'
import { sumAndNormalizeGroupCells } from '../../src/renderer/components/analyze/key-heatmap-helpers'
import { buildLearningCurve } from '../../src/renderer/components/analyze/analyze-ergonomics-curve'
import { AppUsageChart } from '../../src/renderer/components/analyze/AppUsageChart'
import { TypingProfileCard } from '../../src/renderer/components/analyze/TypingProfileCard'
import { TypingAnalyticsView } from '../../src/renderer/components/analyze/TypingAnalyticsView'
import { buildErgonomicsByPos } from '../../src/shared/kle/kle-ergonomics'
import * as data from './pipette-analyze-data'
import { record, encode } from './pipette-analyze-recorder'

const keep = (name: string, args: unknown[], result: unknown): void => record('edges', name, encode(args), encode(result), true)
const settle = (): Promise<void> => act(async () => { await new Promise((resolve) => setTimeout(resolve, 5)) })

function api(map: Record<string, (...args: unknown[]) => unknown>): void {
  Object.defineProperty(window, 'vialAPI', {
    configurable: true,
    value: new Proxy({}, {
      get: (_, name: string) => {
        if (name === 'syncOnUnitApplied') return () => () => {}
        return async (...args: unknown[]) => (name in map ? map[name](...args) : null)
      },
    }),
  })
}

const day = (offset: number): string => {
  const date = new Date(2026, 2, 15 + offset)
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`
}

describe('pipette-analyze edges', () => {
  it('records the values on the thresholds', () => {
    // Exactly five percent more and less than the week before.
    for (const current of [10_500, 9_500, 10_499, 9_501]) {
      const daily = [
        { date: day(-8), keystrokes: 10_000, activeMs: 600_000 },
        { date: day(-1), keystrokes: current, activeMs: 600_000 },
      ]
      keep('weekly', [daily, day(0)], computeWeeklyReport(daily, day(0)))
    }
    const hour = (h: number, keystrokes: number) => ({
      minuteMs: new Date(2026, 2, 10, h).getTime(), keystrokes, activeMs: 120_000,
      intervalMinMs: null, intervalP25Ms: null, intervalP50Ms: null, intervalP75Ms: null, intervalMaxMs: null,
    })
    const range = { fromMs: new Date(2026, 2, 9).getTime(), toMs: new Date(2026, 2, 11).getTime() }
    for (const rows of [[hour(9, 800), hour(10, 700), hour(11, 600)], [hour(9, 800), hour(10, 700), hour(11, 600), hour(12, 500)]]) {
      keep('fatigue', [rows, range], classifyFatigue(rows, range))
    }
    for (const same of [159, 160, 79, 80]) {
      const hist = [0, 0, 0, 0, 0, 0, 0, 0]
      const pairs = new Map([['left-index_left-index', { count: same, hist }], ['left-index_right-index', { count: 2000 - same, hist }]])
      keep('sfb', [pairs], classifySfbFromPairs(pairs))
    }
    // Taps under 80 ms, holds over 250 ms, and a gap share around one percent.
    for (const gap of [9, 10, 11]) {
      const hist = [0, 990, 0, 0, gap, 0, 500, 0]
      keep('tapping-term', [hist, 250], analyzeTappingTerm(hist, 250))
    }
    const cells = new Map([[0, { '0,0': { total: 10, tap: 8, hold: 2 } }]])
    for (const span of [30_000, 60_000, 1_800_000, 3_600_000, 7_200_000]) {
      const short = { fromMs: 0, toMs: span }
      keep('per-hour', [cells, short], sumAndNormalizeGroupCells([0], cells, short, 'perHour'))
    }
  })

  it('records the learning curve over whole days', () => {
    const keys = data.layout().keys
    const byPos = buildErgonomicsByPos(keys)
    for (const zone of data.ZONES) {
      const home = process.env.TZ
      process.env.TZ = zone
      // The second number is the minimum sample and one less.
      for (const [days, count] of [[1, 5000], [3, 5000], [1, 1000], [1, 999]]) {
        const rows = Array.from({ length: days }, (_, i) => ({ dayMs: new Date(2026, 2, 6 + i).getTime(), layer: 0, row: 2, col: 3, count, tap: count, hold: 0 }))
        const range = { fromMs: new Date(2026, 2, 6).getTime(), toMs: new Date(2026, 2, 6 + days).getTime() }
        keep('learning', [rows, range], buildLearningCurve({ rows, range, period: 'week', ergonomicsByPos: byPos, minSampleKeystrokes: 1000 }))
      }
      process.env.TZ = home
    }
  })

  it('records what the app slices and the profile window keep', async () => {
    const range = { fromMs: 0, toMs: 1 }
    for (const usage of [[['Big', 98], ['Edge', 2]], [['Big', 981], ['Under', 19]], [['Big', 979], ['Over', 21]]] as const) {
      const rows = usage.map(([name, keystrokes]) => ({ name, keystrokes, activeMs: 1 }))
      api({ typingAnalyticsGetAppUsageForRange: () => rows })
      captured.pie = []
      const view = render(createElement(AppUsageChart, { uid: 'u', range, deviceScopes: ['own'] }))
      await settle()
      expect(captured.pie.length).toBeGreaterThan(0)
      keep('app-usage', [rows], captured.pie.map((s) => [s.name, s.value]))
      view.unmount()
      cleanup()
    }

    vi.useFakeTimers({ toFake: ['Date'], now: data.NOW_MS })
    const result = (date: Date, keystrokes: number) => ({
      date: date.toISOString(), wpm: 60, accuracy: 97, wordCount: 25, correctChars: 250, incorrectChars: 5, durationSeconds: 47, mode: 'words', language: 'english',
      kspcKeystrokes: keystrokes, kspcChars: 100,
    })
    api({ typingAnalyticsListMinuteStatsLocal: () => [], typingAnalyticsListMinuteStats: () => [], typingAnalyticsGetBigramAggregateForRange: () => ({ view: 'top', entries: [], truncated: false }) })
    for (const last of [new Date(2026, 2, 15, 23, 59, 59, 500), new Date(2026, 2, 15, 23, 59, 59, 0), new Date(2026, 2, 16, 0, 0, 0, 0)]) {
      const results = [result(new Date(2026, 2, 12, 12), 110), result(last, 500)]
      captured.items = []
      const view = render(createElement(TypingProfileCard, { uid: 'u', deviceScope: 'own', appScopes: [], typingTestScopes: [], runIdScopes: [], daily: [], today: day(0), snapshot: null, fingerOverrides: {}, typingTestResults: results as never }))
      await settle()
      const kspc = captured.items.find((i) => i.labelKey === 'analyze.summary.profile.kspcLabel')!
      keep('profile-window', [results, day(0)], kspc.value)
      view.unmount()
      cleanup()
    }

    api({ typingAnalyticsListKeyboards: () => [] })
    captured.range = null
    render(createElement(Fragment, null, createElement(TypingAnalyticsView, {})))
    await settle()
    keep('default-range', [data.NOW_MS], captured.range)
    cleanup()
    vi.useRealTimers()
  })
})
