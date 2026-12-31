// @vitest-environment jsdom
// SPDX-License-Identifier: GPL-2.0-or-later
// What the page around the tabs shows: the skip rate warning, the layout
// comparison's columns, and chart sizes and titles.

import { createElement } from 'react'
import { render, cleanup, waitFor, act, fireEvent } from '@testing-library/react'
import { describe, it, expect, vi } from 'vitest'

const state = vi.hoisted(() => ({ skip: { A: null as number | null, B: null as number | null }, reported: [] as (number | null)[] }))

vi.mock('react-i18next', async () => {
  const recorder = await import('./pipette-analyze-recorder')
  return { useTranslation: () => ({ t: recorder.realT, i18n: { language: 'builtin:en' } }) }
})
vi.mock('../../src/renderer/components/analyze/AnalyzePane', async () => {
  const react = await import('react')
  return {
    AnalyzePane: (props: { paneKey: 'A' | 'B'; onSkipPercentChange: (v: number | null) => void }) => {
      react.useEffect(() => { props.onSkipPercentChange(state.skip[props.paneKey]) }, [props.paneKey, props.onSkipPercentChange])
      return null
    },
  }
})
vi.mock('../../src/renderer/hooks/useKeyLabelLookup', () => {
  const lookup = { ensure: async () => {}, getMap: () => ({}), getName: (id: string) => (id === 'colemak' ? 'Colemak' : undefined) }
  return { useKeyLabelLookup: () => lookup }
})

import { TypingAnalyticsView } from '../../src/renderer/components/analyze/TypingAnalyticsView'
import { LayoutComparisonView } from '../../src/renderer/components/analyze/LayoutComparisonView'
import { StreakGoalCard } from '../../src/renderer/components/analyze/StreakGoalCard'
import * as data from './pipette-analyze-data'
import { record, encode } from './pipette-analyze-recorder'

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

describe('pipette-analyze page', () => {
  it('records the skip rate warning', async () => {
    api({ typingAnalyticsListKeyboards: () => [{ uid: 'u', productName: 'Pad', vendorId: 1, productId: 2 }] })
    Object.defineProperty(window, 'innerWidth', { configurable: true, value: 3000 })
    const rates = [null, 0, 0.05, 0.0500001, 0.123456, 0.999, 1]
    for (const a of rates) {
      for (const b of [null, 0.01, 0.25]) {
        for (const split of [false, true]) {
          state.skip = { A: a, B: b }
          const view = render(createElement(TypingAnalyticsView, {}))
          await act(async () => { await new Promise((resolve) => setTimeout(resolve, 0)) })
          if (split) {
            await act(async () => {
              fireEvent.click(view.container.querySelector('[data-testid="analyze-split-toggle"]')!)
              await new Promise((resolve) => setTimeout(resolve, 0))
            })
          }
          const warning = view.container.querySelector('[data-testid="analyze-skip-warning"]')
          record('page', 'skip-warning', encode([a, b, split]), warning?.textContent ?? '', true)
          cleanup()
        }
      }
    }
  })

  it('records the comparison columns and the highest skip rate', async () => {
    const target = (layoutId: string, skipRate: number) => ({
      layoutId, totalEvents: 10, skippedEvents: 1, skipRate, fingerLoad: {}, handBalance: { left: 0.5, right: 0.5 }, rowDist: {}, homeRowStay: 0, cellCounts: {},
    })
    for (const targets of [[target('qwerty', 0), target('colemak', 0.07)], [target('qwerty', 0.2), target('gone', 0.1)]]) {
      api({ typingAnalyticsGetLayoutComparisonForRange: () => ({ sourceLayoutId: 'qwerty', targets }) })
      state.reported.length = 0
      const view = render(createElement(LayoutComparisonView, {
        uid: 'u', range: { fromMs: 0, toMs: 1 }, deviceScopes: ['own'], appScopes: [], typingTestScopes: [], runIdScopes: [], snapshot: data.snapshot(6),
        filter: { sourceLayoutId: 'qwerty', targetLayoutId: targets[1].layoutId }, fingerOverrides: {}, onSkipPercentChange: (v: number | null) => state.reported.push(v),
      }))
      await waitFor(() => expect(view.container.querySelector('table')).not.toBeNull())
      const columns = [...view.container.querySelectorAll('thead th')].map((th) => th.textContent)
      const swatches = [...view.container.querySelectorAll('span[style*="background"]')].map((s) => (s as HTMLElement).style.backgroundColor)
      record('page', 'comparison', encode([targets]), encode({ columns, skip: state.reported.at(-1), swatches }), true)
      cleanup()
    }
  })

  it('records the saved goal', async () => {
    const ago = (days: number): string => new Date(data.NOW_MS - days * data.DAY_MS).toISOString()
    const earlierToday = new Date(data.NOW_MS - 3_600_000).toISOString()
    const stored: unknown[] = [
      null, {}, { goalDays: 3, goalKeystrokes: 300 },
      { goalDays: 3, goalKeystrokes: 300, goalHistory: [{ days: 5, keystrokes: 500, effectiveFrom: ago(4) }] },
      { goalDays: 3, goalKeystrokes: 300, goalHistory: [{ days: 5, keystrokes: 500, effectiveFrom: earlierToday }] },
    ]
    const home = process.env.TZ
    for (const zone of data.ZONES) {
      process.env.TZ = zone
      vi.useFakeTimers({ toFake: ['Date'], now: data.NOW_MS })
      for (const analyze of stored) {
        for (const [keystrokes, days] of [['400', '3'], ['300', '7'], ['300', '3'], ['1000', '10'], ['1', '1']]) {
          let patch: unknown = null
          api({
            pipetteSettingsGet: () => (analyze === null ? null : { analyze }),
            pipetteSettingsPatch: (_, value) => { patch = value },
          })
          const view = render(createElement(StreakGoalCard, { uid: 'u', daily: [], today: '2026-03-15' }))
          await act(async () => { await new Promise((resolve) => setTimeout(resolve, 0)) })
          const field = (name: string) => view.container.querySelector(`[data-testid="analyze-streak-goal-${name}"]`) as HTMLInputElement
          for (const [name, text] of [['keystrokes', keystrokes], ['days', days]]) {
            fireEvent.change(field(name), { target: { value: text } })
            fireEvent.blur(field(name))
          }
          const confirm = view.container.querySelector('[data-testid$="-confirm"]')
          if (confirm !== null) {
            await act(async () => {
              fireEvent.mouseDown(confirm)
              await new Promise((resolve) => setTimeout(resolve, 0))
            })
          }
          record('page', 'goal-save', encode([analyze, { days: Number(days), keystrokes: Number(keystrokes) }, new Date().toISOString()]), encode(patch), true)
          cleanup()
        }
      }
      vi.useRealTimers()
    }
    process.env.TZ = home
  })
})
