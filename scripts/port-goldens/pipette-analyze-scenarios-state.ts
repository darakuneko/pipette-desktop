// @vitest-environment jsdom
// SPDX-License-Identifier: GPL-2.0-or-later
// The stored filters and settings, the choices derived from them and the
// filter row's controls, run through the renderer's hooks and components.

import { createElement, useState } from 'react'
import { render, renderHook, cleanup, waitFor, act, fireEvent } from '@testing-library/react'
import { describe, it, expect, vi } from 'vitest'

const captured = vi.hoisted(() => {
  // The default filters take the calendar's month when their module loads.
  vi.useFakeTimers({ toFake: ['Date'], now: 1773543600000 })
  return { day: [] as Record<string, unknown>[], remotes: null as string[] | null }
})

vi.mock('react-i18next', async () => {
  const recorder = await import('./pipette-analyze-recorder')
  return { useTranslation: () => ({ t: recorder.realT, i18n: { language: 'builtin:en' } }) }
})
vi.mock('react-day-picker', () => ({
  DayPicker: (props: Record<string, unknown>) => {
    captured.day.push(props)
    return null
  },
}))
vi.mock('../../src/renderer/hooks/useAnalyzeScopeOptions', () => {
  const cache = new Map<string, unknown>()
  return {
    useAnalyzeScopeOptions: () => {
      const key = JSON.stringify(captured.remotes)
      if (!cache.has(key)) {
        cache.set(key, {
          deviceInfos: { own: null, remotes: (captured.remotes ?? []).map((machineHash) => ({ machineHash })), loaded: captured.remotes !== null, error: false },
          snapshotSummaries: [], summariesLoading: false,
        })
      }
      return cache.get(key)
    },
  }
})
vi.mock('../../src/renderer/hooks/useKeyLabelLookup', () => {
  const lookup = { ensure: async () => {}, getMap: () => undefined, getName: () => undefined }
  return { useKeyLabelLookup: () => lookup }
})

import { useAnalyzeFilters } from '../../src/renderer/hooks/useAnalyzeFilters'
import { useAnalyzeFilterStore } from '../../src/renderer/hooks/useAnalyzeFilterStore'
import { useRunLabels } from '../../src/renderer/hooks/useRunLabels'
import { useAnalyzePaneStoreActions } from '../../src/renderer/components/analyze/use-analyze-pane-store-actions'
import { useAnalyzePanePrefs } from '../../src/renderer/components/analyze/use-analyze-pane-prefs'
import { useAnalyzePaneSnapshot } from '../../src/renderer/components/analyze/use-analyze-pane-snapshot'
import { useAnalyzePaneLabels } from '../../src/renderer/components/analyze/use-analyze-pane-labels'
import { RangeDayPicker } from '../../src/renderer/components/analyze/RangeDayPicker'
import { KeymapSnapshotTimeline } from '../../src/renderer/components/analyze/KeymapSnapshotTimeline'
import { MultiSelectPopover } from '../../src/renderer/components/analyze/MultiSelectPopover'
import { AnalyzeExportModal } from '../../src/renderer/components/analyze/AnalyzeExportModal'
import { BigramsChart } from '../../src/renderer/components/analyze/BigramsChart'
import { recreateKeyboardKeycodes } from '../../src/shared/keycodes/keycodes'
import * as data from './pipette-analyze-data'
import { record, encode } from './pipette-analyze-recorder'

vi.useRealTimers()

const tick = (): Promise<void> => act(async () => { await new Promise((resolve) => setTimeout(resolve, 0)) })

let answers: Record<string, (...args: unknown[]) => unknown> = {}
function api(map: Record<string, (...args: unknown[]) => unknown>): void {
  answers = map
  Object.defineProperty(window, 'vialAPI', {
    configurable: true,
    value: new Proxy({}, {
      get: (_, name: string) => {
        if (name === 'syncOnUnitApplied') return () => () => {}
        return async (...args: unknown[]) => {
          if (name in answers) return answers[name](...args)
          throw new Error(`no answer for ${name}`)
        }
      },
    }),
  })
}

const SAVED: unknown[] = [
  null,
  {},
  { deviceScopes: ['all', 'own'], appScopes: [' Code ', 'Code', '', 'Term'], filterDimension: 'typingTest' },
  {
    deviceScopes: [{ kind: 'hash', machineHash: 'abc' }, 'own', 'own'], appScopes: ['Code'], typingTestScopes: ['words (english)'], runIdScopes: ['r1', 'r2'],
    filterDimension: 'typingTest',
    heatmap: { selectedLayers: [0, 2], groups: [[0, 2]], frequentUsedN: 30, aggregateMode: 'char', normalization: 'perHour', keyGroupFilter: 'modifier', mode: 'speed' },
    wpm: { viewMode: 'timeOfDay', minActiveMs: 120_000, granularity: 3_600_000 },
    interval: { unit: 'ms', viewMode: 'distribution', distributionSection: 'duration' },
    activity: { metric: 'sessions', view: 'calendar', calendar: { normalization: 'shareOfTotal', monthsToShow: 12, endMonthIso: '2025-11' } },
    layer: { viewMode: 'activations', baseLayer: 1 },
    ergonomics: { viewMode: 'learning', period: 'month', minSampleKeystrokes: 500 },
    bigrams: { topLimit: 30, slowLimit: 40, fingerLimit: 50, pairIntervalThresholdMs: 250, gram: 3 },
    layoutComparison: { sourceLayoutId: 'colemak', targetLayoutId: 'dvorak' },
  },
  { heatmap: { mode: 'duration' }, wpm: { granularity: 'auto' }, activity: { calendar: { monthsToShow: 1 } }, layoutComparison: { targetLayoutId: null }, runIdScopes: ['r1'] },
  { filterDimension: 'bogus', appScopes: ['Code'], typingTestScopes: ['x'], runIdScopes: ['r'] },
  { filterDimension: 'typingTest', appScopes: ['Code'], runIdScopes: ['r'] },
]

describe('pipette-analyze state', () => {
  it('records the stored filters and the saved conditions', async () => {
    for (const [index, saved] of SAVED.entries()) {
      for (const [pane, tab] of [['A', 'summary'], ['B', 'byApp']] as const) {
        const patches: unknown[] = []
        const field = pane === 'B' ? 'compareFilters' : 'filters'
        api({
          pipetteSettingsGet: () => (saved === null ? null : { analyze: { [field]: saved } }),
          pipetteSettingsPatch: (_, patch) => { patches.push(patch) },
        })
        const uid = `u${index}${pane}`
        const hook = renderHook(() => useAnalyzeFilters(uid, pane, tab))
        await waitFor(() => expect(hook.result.current.ready).toBe(true))
        const r = hook.result.current
        const month = data.NOW_MS
        record('state', 'restore', encode([saved, pane, tab, month]), encode({
          filters: r.filters, rawApp: r.rawAppScopes, rawTypingTest: r.rawTypingTestScopes, rawRun: r.rawRunIdScopes,
        }), true)
        act(() => { hook.result.current.setWpm({}) })
        await waitFor(() => expect(patches.length).toBeGreaterThan(0))
        record('state', 'patch', encode([saved, pane]), encode(patches.at(-1)), true)
        hook.unmount()
        cleanup()
      }
    }

    const conditions = { device: 'All devices', app: '', keymap: 'Current keymap', range: '2026-01-01 00:00 - 2026-01-02 00:00' }
    let entryJson = ''
    let summary: unknown = null
    const compose = (start: unknown) => renderHook(() => {
      const f = useAnalyzeFilters('u', 'A')
      const [tab, setTab] = useState('wpm')
      const [range, setRange] = useState({ fromMs: 1000.5, toMs: 2000 })
      const actions = useAnalyzePaneStoreActions({
        selectedUid: 'u', selected: { uid: 'u', productName: 'Pad', vendorId: 1, productId: 2 }, analysisTab: tab as never, setAnalysisTab: setTab as never, range, setRange,
        deviceScopes: f.filters.deviceScopes, setDeviceScopes: f.setDeviceScopes, rawAppScopes: f.rawAppScopes, setAppScopes: f.setAppScopes,
        rawTypingTestScopes: f.rawTypingTestScopes, setTypingTestScopes: f.setTypingTestScopes, rawRunIdScopes: f.rawRunIdScopes, setRunIdScopes: f.setRunIdScopes,
        filterDimension: f.filters.filterDimension, setFilterDimension: f.setFilterDimension,
        heatmapFilter: f.filters.heatmap, setHeatmap: f.setHeatmap, wpmFilter: f.filters.wpm, setWpm: f.setWpm, intervalFilter: f.filters.interval, setIntervalFilter: f.setInterval,
        activityFilter: f.filters.activity, setActivity: f.setActivity, layerFilter: f.filters.layer, setLayer: f.setLayer, ergonomicsFilter: f.filters.ergonomics, setErgonomics: f.setErgonomics,
        bigramsFilter: f.filters.bigrams, setBigrams: f.setBigrams, layoutComparisonFilter: f.filters.layoutComparison, setLayoutComparison: f.setLayoutComparison,
        exportCtx: (start === null ? null : { conditions }) as never, fingerAssignments: {}, keymapSnapshot: null,
        layoutLookup: { ensure: async () => {}, getMap: () => undefined, getName: () => undefined } as never,
      })
      return { f, actions, tab, range }
    })
    for (const [index, saved] of SAVED.entries()) {
      api({
        pipetteSettingsGet: () => (saved === null ? null : { analyze: { filters: saved } }),
        pipetteSettingsPatch: () => {},
        analyzeFilterStoreList: () => ({ success: true, entries: [] }),
        hubGetOrigin: () => null,
        analyzeFilterStoreSave: (_, json, __, text) => {
          entryJson = json as string
          summary = text ?? null
          return { success: true, entry: { id: 'e' } }
        },
        analyzeFilterStoreLoad: () => ({ success: true, data: entryJson }),
      })
      const hook = compose(saved)
      await waitFor(() => expect(hook.result.current.f.ready).toBe(true))
      await act(async () => { await hook.result.current.actions.handleSaveFilterSnapshot('name') })
      record('state', 'save', encode([saved, 'wpm', { fromMs: 1000.5, toMs: 2000 }, data.NOW_MS]), encode({ json: entryJson, summary }), true)
      // Loaded over other filters, to see what a condition replaces.
      const other = SAVED[(index + 3) % SAVED.length]
      hook.unmount()
      api({ ...answers, pipetteSettingsGet: () => (other === null ? null : { analyze: { filters: other } }) })
      const target = compose(other)
      await waitFor(() => expect(target.result.current.f.ready).toBe(true))
      await act(async () => { await target.result.current.actions.handleLoadFilterSnapshot('e') })
      const t = target.result.current
      record('state', 'load', encode([entryJson, other, data.NOW_MS]), encode({
        filters: { ...t.f.filters, appScopes: t.f.rawAppScopes, typingTestScopes: t.f.rawTypingTestScopes, runIdScopes: t.f.rawRunIdScopes },
        tab: t.tab, range: t.range,
      }), true)
      target.unmount()
      cleanup()
    }

    const texts = [
      'x', '', '1', '"a"', 'null', '{}', '{"version":1}', '{"version":2,"analysisTab":"wpm","range":{},"filters":{}}',
      '{"analysisTab":"wpm","range":{},"filters":{}}', '{"version":1,"analysisTab":3,"range":{},"filters":{}}',
      '{"version":1,"analysisTab":"wpm","range":null,"filters":{}}', '{"version":1,"analysisTab":"wpm","range":{"fromMs":1,"toMs":2},"filters":null}',
      '{"version":1,"analysisTab":"layer","range":{"fromMs":1,"toMs":2},"filters":{"wpm":{}}}', '{"version":"1","analysisTab":"wpm","range":{},"filters":{}}',
    ]
    for (const text of texts) {
      api({ analyzeFilterStoreLoad: () => ({ success: true, data: text }), analyzeFilterStoreList: () => ({ success: true, entries: [] }) })
      const hook = renderHook(() => useAnalyzeFilterStore({ uid: 'u' }))
      let loaded: unknown = null
      await act(async () => { loaded = await hook.result.current.loadSnapshot('e') })
      record('state', 'parse', encode([text]), encode({ loaded: loaded !== null, error: hook.result.current.error }), true)
      hook.unmount()
    }
  })

  it('records the pane settings and the choices derived from the data', async () => {
    const analyzeValues: unknown[] = [
      undefined, {}, { showBenchmark: false }, { showBenchmark: true, fingerAssignments: { '1,2': 'left-index', '0,0': 'right-thumb' } },
    ]
    for (const [index, analyze] of analyzeValues.entries()) {
      api({ pipetteSettingsGet: () => (analyze === undefined ? {} : { analyze }) })
      const hook = renderHook(() => useAnalyzePanePrefs(`p${index}`))
      await tick()
      await waitFor(() => expect(hook.result.current.fingersLoading).toBe(false))
      record('state', 'prefs', encode([analyze ?? null]), encode({
        fingerAssignments: hook.result.current.fingerAssignments, showBenchmark: hook.result.current.showBenchmark,
      }), true)
      hook.unmount()
    }

    const withTapHold = data.snapshot(6)
    const without = { ...withTapHold, keymap: withTapHold.keymap.map((l) => l.map((r) => r.map(() => 'KC_A'))) }
    const scopesList = [['own'], ['all'], [{ kind: 'hash', machineHash: 'a' }], [{ kind: 'hash', machineHash: 'gone' }, 'own'], [{ kind: 'hash', machineHash: 'gone' }]]
    for (const [snapshotKind, snapshot] of [['tapHold', withTapHold], ['plain', without], ['none', null]] as const) {
      for (const section of ['interval', 'duration', 'tappingTerm'] as const) {
        for (const scopes of scopesList) {
          for (const remotes of [null, ['a']]) {
            captured.remotes = remotes
            api({ typingAnalyticsGetKeymapSnapshotForRange: () => snapshot })
            const pruned: unknown[] = []
            const range = { fromMs: 0, toMs: 10 }
            const setRange = () => {}
            const setLayer = () => {}
            const setDeviceScopes = (v: readonly unknown[]) => { pruned.push(v) }
            const hook = renderHook(() => useAnalyzePaneSnapshot({
              selectedUid: 'u', range, setRange, nowMs: 100, analysisTab: 'interval', activityView: 'grid', layerBaseLayer: 0, setLayer,
              deviceScopes: scopes as never, setDeviceScopes, distributionSection: section,
            }))
            await waitFor(() => expect(hook.result.current.snapshotLoading).toBe(false))
            const r = hook.result.current
            record('state', 'derived', encode([snapshotKind, section, scopes, remotes]), encode({
              available: r.availableDistributionSections, effective: r.effectiveDistributionSection,
              applies: snapshot !== null && r.effectiveSnapshot !== null, pruned: pruned[0] ?? null,
            }), true)
            hook.unmount()
          }
        }
      }
    }
    captured.remotes = null
  })

  it('records the filter row labels', async () => {
    const results = [
      { date: '2026-03-10T01:00:00.000Z', wpm: 60, accuracy: 97, wordCount: 25, correctChars: 250, incorrectChars: 5, durationSeconds: 47, runId: 'named', name: 'Morning' },
      { date: '2026-03-11T02:30:00.000Z', wpm: 60, accuracy: 97, wordCount: 25, correctChars: 250, incorrectChars: 5, durationSeconds: 47, runId: 'nameless', name: '' },
      { date: 'bad date', wpm: 60, accuracy: 97, wordCount: 25, correctChars: 250, incorrectChars: 5, durationSeconds: 47, runId: 'odd' },
      { date: '2026-03-12T01:00:00.000Z', wpm: 60, accuracy: 97, wordCount: 25, correctChars: 250, incorrectChars: 5, durationSeconds: 47 },
    ]
    api({
      pipetteSettingsGet: () => ({ typingTestResults: results }),
      typingAnalyticsListTypingTestRunsForRange: () => [{ runId: 'nameless', firstMs: data.NOW_MS }, { runId: 'unsaved', firstMs: data.NOW_MS - 5000 }],
    })
    const query = { range: { fromMs: 0, toMs: 1 }, deviceScopes: ['own'] as const, materialScopes: [] }
    const hook = renderHook(() => useRunLabels('u', query))
    await waitFor(() => expect(hook.result.current.runs.length).toBe(2))
    await tick()
    const ids = ['named', 'nameless', 'odd', 'unsaved', 'unknown']
    record('state', 'run-labels', encode([results, ids]), encode(ids.map((id) => hook.result.current.labelFor(id))), true)
    hook.unmount()

    const summaries = [{ savedAt: 1_000_000 }, { savedAt: data.NOW_MS - data.DAY_MS }]
    for (const [snapshot, selected, list, apps] of [
      [null, null, summaries, []], [{}, null, summaries, ['Code']], [{}, summaries[1].savedAt, summaries, ['Code', 'Term']],
      [{}, summaries[0].savedAt, summaries, []], [{}, 5_000_000, [], []],
    ] as const) {
      const labels = renderHook(() => useAnalyzePaneLabels({
        selectedUid: 'u', selected: { uid: 'u', productName: 'Pad' } as never, range: { fromMs: 0, toMs: 1 }, deviceScopes: ['own'], appScopes: [...apps],
        typingTestScopes: [], rawTypingTestScopes: [], runIdScopes: [], filterDimension: 'app', deviceInfos: { own: null, remotes: [] } as never,
        effectiveSnapshot: snapshot as never, selectedSnapshotSavedAt: selected, snapshotSummaries: list as never,
        heatmapFilter: {} as never, wpmFilter: {} as never, intervalFilter: {} as never, activityFilter: {} as never, layerFilter: {} as never,
        bigramsFilter: {} as never, layoutComparisonFilter: {} as never, fingerAssignments: {},
      }))
      const conditions = labels.result.current.exportCtx!.conditions
      record('state', 'conditions', encode([snapshot !== null, selected, list.map((s) => s.savedAt), apps]), encode({ keymap: conditions.keymap, app: conditions.app }), true)
      labels.unmount()
    }

    const options = [{ value: 'a', label: 'Alpha' }, { value: 'b', label: 'Beta' }, { value: 'c', label: 'Gamma' }]
    for (const value of [[], ['a'], ['c', 'a'], ['gone'], ['gone', 'b'], ['a', 'b', 'c']]) {
      for (const offered of [options, []]) {
        const changes: string[][] = []
        const view = render(createElement(MultiSelectPopover, { options: offered, value, onChange: (v: string[]) => changes.push(v), i18nPrefix: 'analyze.filters.appOption', testId: 'multi' }))
        const trigger = view.container.querySelector('button')!
        const pruned = changes[0] ?? null
        const label = trigger.textContent
        fireEvent.click(trigger)
        const toggled: (string[] | null)[] = []
        for (const box of [...document.body.querySelectorAll('input[type="checkbox"]')]) {
          changes.length = 0
          fireEvent.click(box)
          toggled.push(changes[0] ?? null)
        }
        record('state', 'multi-select', encode([offered.map((o) => o.value), value]), encode({ pruned, label, toggled: toggled.slice(-offered.length) }), true)
        cleanup()
      }
    }
  })

  it('records the period controls', async () => {
    const day = (ms: number) => new Date(ms)
    const home = process.env.TZ
    for (const zone of data.ZONES) {
      process.env.TZ = zone
      for (const bounds of [null, { lo: data.NOW_MS - 10 * data.DAY_MS - 3_600_000, hi: data.NOW_MS - data.DAY_MS }]) {
        for (const range of [
          { fromMs: data.NOW_MS - 7 * data.DAY_MS + 12_345, toMs: data.NOW_MS },
          { fromMs: data.NOW_MS - 3 * data.DAY_MS, toMs: data.NOW_MS - 2 * data.DAY_MS },
          { fromMs: data.CHANGE_DAYS[2], toMs: data.CHANGE_DAYS[2] },
        ]) {
          let changed: unknown = null
          const view = render(createElement(RangeDayPicker, {
            range, snapshotBoundaries: bounds, nowMs: data.NOW_MS, onChange: (r: unknown) => { changed = r }, labelKey: 'analyze.filters.range', testIdPrefix: 'range',
          }))
          const button = view.container.querySelector('button')!
          const label = button.textContent!.replace('▾', '')
          captured.day.length = 0
          fireEvent.click(button)
          const picker = captured.day.at(-1)!
          const disabled = (picker.disabled as { before?: Date; after?: Date }[]).map((m) => [m.before?.getTime() ?? null, m.after?.getTime() ?? null])
          const inputs = [...document.body.querySelectorAll('input[type="time"]')] as HTMLInputElement[]
          record('state', 'picker', encode([range, bounds, data.NOW_MS]), encode({ label, disabled, clocks: inputs.map((i) => i.value) }), true)
          for (const [from, to] of [[-9, -5], [-20, 3], [-1, -1], [-2, -8]]) {
            changed = null
            act(() => { (picker.onSelect as (r: unknown) => void)({ from: day(data.NOW_MS + from * data.DAY_MS), to: day(data.NOW_MS + to * data.DAY_MS) }) })
            record('state', 'pick-days', encode([range, bounds, data.NOW_MS, data.NOW_MS + from * data.DAY_MS, data.NOW_MS + to * data.DAY_MS]), encode(changed), true)
          }
          for (const [index, side] of ['from', 'to'].entries()) {
            for (const clock of ['00:00', '08:30', '23:59', '02:30']) {
              changed = null
              fireEvent.change([...document.body.querySelectorAll('input[type="time"]')][index], { target: { value: clock } })
              record('state', 'pick-clock', encode([side, range, bounds, data.NOW_MS, clock]), encode(changed), true)
            }
          }
          cleanup()
        }
      }
    }
    process.env.TZ = home

    for (const [savedAts, selected] of [[[], null], [[100_000], null], [[100_000, 200_000, data.NOW_MS], null], [[100_000, 200_000, data.NOW_MS], 100_000], [[100_000, 200_000], 999]] as const) {
      const view = render(createElement(KeymapSnapshotTimeline, { summaries: savedAts.map((savedAt) => ({ savedAt })) as never, selectedSavedAt: selected, onSelectSnapshot: () => {} }))
      const select = view.container.querySelector('select')
      record('state', 'timeline', encode([savedAts, selected]), encode(select === null ? null : {
        value: select.value, options: [...select.querySelectorAll('option')].map((o) => [o.value, o.textContent]),
      }), true)
      cleanup()
    }
  })

  it('records the export files and the list controls', async () => {
    recreateKeyboardKeycodes({ vialProtocol: 6, layers: 4, macroCount: 16, tapDanceCount: 4, customKeycodes: null, midi: '', supportedFeatures: new Set() })
    api({})
    const empty = () => []
    const names = ['ListMinuteStatsLocal', 'ListBksMinuteLocal', 'ListItemsLocal', 'ListSessionsLocal', 'ListDurationCells', 'ListMatrixCellsLocal', 'ListLayerUsageLocal', 'GetAppUsageForRange', 'GetWpmByAppForRange', 'ListMinuteStats', 'ListBksMinute', 'ListItems', 'ListSessions', 'ListMatrixCells', 'ListLayerUsage']
    let files: { name: string }[] = []
    api({
      ...Object.fromEntries(names.map((n) => [`typingAnalytics${n}`, empty])),
      typingAnalyticsGetMatrixHeatmapForRange: () => ({}),
      typingAnalyticsGetBigramAggregateForRange: () => ({ view: 'top', entries: [], truncated: false }),
      typingAnalyticsGetLayoutComparisonForRange: () => ({ targets: [] }),
      pipetteSettingsGet: () => null,
      keyLabelStoreGet: () => ({ success: true, data: { data: { name: 'L', map: {} } } }),
      exportCsvBundle: (bundle) => { files = bundle as { name: string }[]; return { success: true } },
    })
    const range = { fromMs: data.NOW_MS - data.DAY_MS, toMs: data.NOW_MS }
    for (const hasSnapshot of [true, false]) {
      for (const targetLayoutId of ['colemak', null]) {
        for (const viewMode of ['timeSeries', 'distribution'] as const) {
          const ctx = {
            uid: 'u', keyboardName: 'My Pad (左)', machineHashOrAll: 'all', range, deviceScope: 'own', appScopes: [], typingTestScopes: [], runIdScopes: [], snapshot: hasSnapshot ? data.snapshot(6) : null,
            heatmap: { selectedLayers: [0], groups: [[0]], frequentUsedN: 10, aggregateMode: 'cell', normalization: 'absolute', keyGroupFilter: 'all', mode: 'count' },
            wpm: { granularity: 'auto', viewMode: 'timeSeries', minActiveMs: 60_000 }, interval: { viewMode, granularity: 'auto' },
            activity: { metric: 'wpm', minActiveMs: 60_000 }, layer: { baseLayer: 0 }, bigrams: { gram: 2 },
            layoutComparison: { sourceLayoutId: 'qwerty', targetLayoutId }, fingerOverrides: {}, conditions: { device: 'd', keymap: 'k', range: 'r', app: 'a' },
          }
          files = []
          render(createElement(AnalyzeExportModal, { isOpen: true, onClose: () => {}, ctx: ctx as never }))
          const toggles = [...document.body.querySelectorAll('[data-testid^="analyze-export-toggle-"]')] as HTMLButtonElement[]
          const available = toggles.map((b) => [b.dataset.testid!.replace('analyze-export-toggle-', ''), !b.disabled && b.getAttribute('aria-disabled') !== 'true'])
          await act(async () => {
            fireEvent.click(document.body.querySelector('[data-testid="analyze-export-confirm"]')!)
            await new Promise((resolve) => setTimeout(resolve, 20))
          })
          await waitFor(() => expect(files.length).toBeGreaterThan(0))
          record('state', 'export-files', encode([hasSnapshot, targetLayoutId, viewMode, range]), encode({ names: files.map((f) => f.name), available }), true)
          cleanup()
        }
      }
    }

    const bigrams = data.bigrams().slice(0, 40)
    api({ typingAnalyticsGetBigramAggregateForRange: () => ({ view: 'top', entries: bigrams, truncated: false }) })
    const noop = () => {}
    const thresholds: number[] = []
    const props = {
      uid: 'u', range: { fromMs: 0, toMs: 1 }, deviceScopes: ['own'] as const, appScopes: [], typingTestScopes: [], runIdScopes: [], topLimit: 15, slowLimit: 10, fingerLimit: 10,
      pairIntervalThresholdMs: 0, gram: 2 as const, snapshot: null, fingerOverrides: {}, onTopLimitChange: noop, onSlowLimitChange: noop, onFingerLimitChange: noop,
      onPairIntervalThresholdChange: (v: number) => thresholds.push(v), onGramChange: noop,
    }
    const view = render(createElement(BigramsChart, props))
    await waitFor(() => expect(view.container.querySelector('table')).not.toBeNull())
    const tables = (): string[][] => [...view.container.querySelectorAll('table')].slice(0, 2).map((table) => [...table.querySelectorAll('tbody tr')].map((tr) => tr.querySelectorAll('td')[1]?.textContent ?? ''))
    const headers = (): string[] => [...view.container.querySelectorAll('th')].map((th) => th.textContent ?? '')
    const steps: unknown[] = [{ table: -1, column: -1, headers: headers(), pairs: tables() }]
    for (const [table, column] of [[0, 2], [0, 3], [0, 3], [0, 4], [1, 3], [1, 2], [1, 5], [1, 5]]) {
      const cell = view.container.querySelectorAll('table')[table].querySelectorAll('th')[column]
      fireEvent.click(cell.querySelector('button') ?? cell)
      steps.push({ table, column, headers: headers(), pairs: tables() })
    }
    const limits = [...view.container.querySelectorAll('select')].map((s) => [...s.querySelectorAll('option')].map((o) => Number(o.value)))
    record('state', 'bigram-sort', encode([bigrams, 15, 10]), encode({ steps, limits }), true)
    const input = view.container.querySelector('input')
    if (input !== null) {
      for (const text of ['250', '12.5', '-3', 'abc', '', ' 40 ', '1e3', '0x10', 'Infinity']) {
        thresholds.length = 0
        fireEvent.change(input, { target: { value: text } })
        // A number input drops what is not a number.
        const typed = input.value
        fireEvent.blur(input)
        record('state', 'threshold', encode([text, typed]), encode(thresholds.at(-1) ?? null), true)
      }
    }
    cleanup()
  })
})
