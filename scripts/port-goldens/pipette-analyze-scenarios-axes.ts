// @vitest-environment jsdom
// SPDX-License-Identifier: GPL-2.0-or-later
// The tick labels the chart library draws on the axes of the trend charts,
// with each line shown and hidden.

import { cloneElement, createElement, type ReactElement } from 'react'
import { render, cleanup, waitFor, act, fireEvent } from '@testing-library/react'
import { describe, it, expect, vi } from 'vitest'

vi.mock('recharts', async (load) => ({
  ...(await load<Record<string, unknown>>()),
  // Large enough that no tick label is left out for lack of room.
  ResponsiveContainer: ({ children }: { children: ReactElement }) => cloneElement(children, { width: 6000, height: 3000 } as never),
}))
vi.mock('react-i18next', async () => {
  const recorder = await import('./pipette-analyze-recorder')
  return { useTranslation: () => ({ t: recorder.realT, i18n: { language: 'builtin:en' } }) }
})

import { WpmChart } from '../../src/renderer/components/analyze/WpmChart'
import { IntervalChart } from '../../src/renderer/components/analyze/IntervalChart'
import { RolloverSection } from '../../src/renderer/components/analyze/RolloverSection'
import { ErgonomicsChart } from '../../src/renderer/components/analyze/ErgonomicsChart'
import * as data from './pipette-analyze-data'
import { record, encode } from './pipette-analyze-recorder'

/** Each axis: its tick labels, where they sit, and where its line starts and
 * ends along the axis. The lines come in the order of the label layers. */
function axes(container: HTMLElement): { axis: string; labels: string[]; at: number[]; line: number[] }[] {
  const lines = [...container.querySelectorAll('.recharts-cartesian-axis')].filter((a) => a.querySelector('.recharts-cartesian-axis-line') !== null)
  return [...container.querySelectorAll('.recharts-cartesian-axis-tick-labels')].map((layer) => {
    const axis = layer.getAttribute('class')!.split(' ').find((c) => /[xy]Axis-tick-labels$/.test(c))!.slice('recharts-'.length, -'-tick-labels'.length)
    const texts = [...layer.querySelectorAll('text')]
    const along = axis === 'xAxis' ? 'x' : 'y'
    const side = lines.filter((a) => a.classList.contains(`recharts-${axis}`))
    const same = [...container.querySelectorAll(`.recharts-cartesian-axis-tick-labels.recharts-${axis}-tick-labels`)].indexOf(layer)
    const line = side[same]?.querySelector('.recharts-cartesian-axis-line')
    return {
      axis,
      labels: texts.map((t) => t.textContent!),
      at: texts.map((t) => Number(t.getAttribute(along))),
      line: line === null || line === undefined ? [] : [Number(line.getAttribute(`${along}1`)), Number(line.getAttribute(`${along}2`))],
    }
  })
}

describe('pipette-analyze axes', () => {
  it('records the drawn ticks', async () => {
    const minutes = data.minuteRows()
    const range = { fromMs: data.NOW_MS - 21 * data.DAY_MS, toMs: data.NOW_MS }
    // Values small and large beside the population averages.
    const slow = minutes.map((r) => ({ ...r, keystrokes: Math.ceil(r.keystrokes / 40) }))
    const quick = minutes.map((r) => ({
      ...r, intervalMinMs: 300, intervalP25Ms: 310, intervalP50Ms: r.intervalP50Ms === null ? null : 320, intervalP75Ms: 330, intervalMaxMs: 340,
    }))
    const bks = data.bksRows(minutes)
    const rollover = data.rolloverRows(minutes)
    let rows = minutes
    const api = { byDay: [] as unknown[] }
    Object.defineProperty(window, 'vialAPI', {
      configurable: true,
      value: new Proxy({}, {
        get: (_, name: string) => {
          if (name === 'syncOnUnitApplied') return () => () => {}
          return async () => {
            if (name.startsWith('typingAnalyticsListMinuteStats')) return rows
            if (name.startsWith('typingAnalyticsListBksMinute')) return bks
            if (name.startsWith('typingAnalyticsGetPeakRecords')) return data.NO_PEAKS
            if (name === 'typingAnalyticsListRolloverMinutes') return rollover
            if (name.startsWith('typingAnalyticsListMatrixCellsByDay')) return api.byDay
            throw new Error(`no answer for ${name}`)
          }
        },
      }),
    })
    const common = { uid: 'u', range, deviceScopes: ['own'] as const, appScopes: [] as string[], typingTestScopes: [] as string[], runIdScopes: [] as string[] }
    const views = {
      wpm: (showBenchmark: boolean) => createElement(WpmChart, { ...common, viewMode: 'timeSeries', granularity: 'auto', minActiveMs: 60_000, showBenchmark }),
      interval: (showBenchmark: boolean) => createElement(IntervalChart, { ...common, viewMode: 'timeSeries', unit: 'sec', granularity: 'auto', showBenchmark }),
      rollover: (showBenchmark: boolean) => createElement(RolloverSection, { ...common, granularity: 'auto', showBenchmark }),
    }
    for (const [name, dataset, shown] of [['wpm', 'plain', minutes], ['wpm', 'slow', slow], ['interval', 'plain', minutes], ['interval', 'quick', quick], ['rollover', 'plain', minutes]] as const) {
      for (const showBenchmark of [true, false]) {
        rows = shown
        cleanup()
        const view = render(views[name](showBenchmark))
        await waitFor(() => expect(view.container.querySelector('.recharts-cartesian-axis-tick-labels')).not.toBeNull())
        await act(async () => { await new Promise((resolve) => setTimeout(resolve, 20)) })
        const hidden: string[] = []
        record('axes', name, encode([dataset, showBenchmark, hidden]), encode(axes(view.container)), true)
        if (name === 'interval') {
          const title = [...view.container.querySelectorAll('text')].map((t) => t.textContent).filter((t) => t!.endsWith('(log)'))
          record('axes', 'interval-title', encode(['sec']), encode(title), true)
        }
        const legend = (): Element[] => [...view.container.querySelectorAll('.recharts-legend-item')]
        for (let i = 0; i < legend().length; i += 1) {
          hidden.push(legend()[i].textContent!)
          await act(async () => {
            fireEvent.click(legend()[i])
            await new Promise((resolve) => setTimeout(resolve, 20))
          })
          record('axes', name, encode([dataset, showBenchmark, [...hidden]]), encode(axes(view.container)), true)
        }
      }
    }
    const byDay = data.matrixByDay()
    api.byDay = byDay
    for (const period of ['week', 'month'] as const) {
      cleanup()
      const long = { ...common, range: { fromMs: data.NOW_MS - 80 * data.DAY_MS, toMs: data.NOW_MS } }
      const view = render(createElement(ErgonomicsChart, { ...long, snapshot: data.snapshot(6), viewMode: 'learning', period, learningMinSampleKeystrokes: 1000 }))
      await waitFor(() => expect(view.container.querySelector('.recharts-cartesian-axis-tick-labels')).not.toBeNull())
      await act(async () => { await new Promise((resolve) => setTimeout(resolve, 20)) })
      record('axes', 'learning', encode([period]), encode(axes(view.container)), true)
    }
    record('axes-data', 'rows', null, encode({ range, minutes, slow, quick, bks, rollover, byDay, now: data.NOW_MS }), true)
  })
})
