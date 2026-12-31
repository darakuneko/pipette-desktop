// SPDX-License-Identifier: GPL-2.0-or-later
// The Analyze filters as a pane shows them: every field filled in. Shared by
// useAnalyzeFilters.ts (renderer), which shows and saves them, and the
// settings file rules (pipette-settings-normalize.ts), which tell a default
// the pane filled in from a value the user chose.

import type {
  ActivityCalendarFilters,
  ActivityFilters,
  BigramFilters,
  DeviceScope,
  ErgonomicsFilters,
  FilterDimension,
  HeatmapFilters,
  IntervalFilters,
  LayerFilters,
  LayoutComparisonFilters,
  WpmFilters,
} from './types/analyze-filters'

/** Local-wall-clock `YYYY-MM` for `ms`. Companion to `toLocalDate`
 * (analyze-streak-goal.ts). */
export function toLocalMonth(ms: number): string {
  const d = new Date(ms)
  const y = d.getFullYear().toString().padStart(4, '0')
  const m = (d.getMonth() + 1).toString().padStart(2, '0')
  return `${y}-${m}`
}

/** Default minimum keystrokes required for a bucket to count toward
 * trend summaries. Buckets below this stay visible (so empty-week
 * gaps don't create misleading jumps) but are flagged
 * `qualified = false` so the chart can dim or annotate them. */
export const DEFAULT_LEARNING_MIN_SAMPLE = 1000

export interface AnalyzeFiltersState {
  /** Single-select Device filter — held as an array so the persisted
   * filter shape and `normalizeDeviceScopes` invariants stay stable.
   * Always pre-normalized: dedupe + `'all'` exclusivity + length cap
   * (`MAX_DEVICE_SCOPES = 1`) are handled inside `setDeviceScopes`
   * (useAnalyzeFilters.ts) so consumers can rely on the canonical shape without re-running the
   * normalizer themselves. */
  deviceScopes: DeviceScope[]
  /** Per-app filter restricting all charts to minutes tagged with
   * one of these application names. Empty array = "no app filter"
   * (every minute, including mixed/unknown). The dropdown's option
   * list is fetched from the analyze range; stale persisted names
   * are silently dropped on next load via `normalizeAppScopes`. */
  appScopes: string[]
  /** Selected typing-test labels (custom = text name, normal =
   * `mode (language)`). Empty = no filter. Same semantics as appScopes. */
  typingTestScopes: string[]
  /** Selected run ids — second-level filter under `typingTestScopes`.
   * Only applies while the typingTest dimension is active; zeroed in the
   * effective filters otherwise. Empty = no run filter. */
  runIdScopes: string[]
  /** Which of `appScopes` / `typingTestScopes` is active. The inactive
   * one is preserved here but zeroed in the effective filters
   * useAnalyzeFilters returns, so toggling back restores the prior selection. */
  filterDimension: FilterDimension
  heatmap: Required<HeatmapFilters>
  wpm: Required<WpmFilters>
  interval: Required<IntervalFilters>
  // Activity carries a nested `calendar` object — `Required<ActivityFilters>`
  // alone would only force the outer fields, leaving every calendar field
  // optional. Make the calendar shape explicitly required so consumers
  // can read `state.activity.calendar.valueMetric` without a guard.
  activity: Required<Omit<ActivityFilters, 'calendar'>> & { calendar: Required<ActivityCalendarFilters> }
  layer: Required<LayerFilters>
  ergonomics: Required<ErgonomicsFilters>
  bigrams: Required<BigramFilters>
  layoutComparison: Required<LayoutComparisonFilters>
}

export const DEFAULT_ANALYZE_FILTERS: AnalyzeFiltersState = {
  deviceScopes: ['own'],
  appScopes: [],
  typingTestScopes: [],
  runIdScopes: [],
  filterDimension: 'app',
  heatmap: {
    selectedLayers: [0],
    groups: [[0]],
    frequentUsedN: 10,
    aggregateMode: 'cell',
    normalization: 'absolute',
    keyGroupFilter: 'all',
    mode: 'count',
  },
  wpm: {
    viewMode: 'timeSeries',
    minActiveMs: 60_000,
    granularity: 'auto',
  },
  interval: {
    unit: 'sec',
    viewMode: 'timeSeries',
    distributionSection: 'interval',
  },
  activity: {
    metric: 'keystrokes',
    view: 'grid',
    // `endMonthIso` snapshots the current local wall-clock month at
    // module load. A static default would freeze the calendar's window
    // at "the month this build shipped"; restoreFilters
    // (useAnalyzeFilters.ts) re-applies this default on every load so the
    // seed stays current across launches.
    calendar: {
      normalization: 'absolute',
      monthsToShow: 6,
      endMonthIso: toLocalMonth(Date.now()),
    },
  },
  layer: {
    viewMode: 'keystrokes',
    baseLayer: 0,
  },
  ergonomics: {
    viewMode: 'snapshot',
    period: 'week',
    minSampleKeystrokes: DEFAULT_LEARNING_MIN_SAMPLE,
  },
  bigrams: {
    topLimit: 10,
    slowLimit: 10,
    fingerLimit: 20,
    pairIntervalThresholdMs: 0,
    gram: 2,
  },
  layoutComparison: {
    sourceLayoutId: 'qwerty',
    targetLayoutId: null,
  },
}
