// SPDX-License-Identifier: GPL-2.0-or-later
// MCP analytics tools over keys and fingers: the key heatmap, bigrams,
// ergonomics, layer usage and the TAPPING_TERM estimate. Per-key data is
// placed with the keymap snapshot recorded for the range, so its QMK ids
// are the ones the counts were typed on.

import { withSerializeProtocol } from '../../../shared/keycodes/with-protocol'
import { serialize } from '../../../shared/keycodes/keycodes'
import { resolveTappingTerm, DEFAULT_TAPPING_TERM_MS } from '../../../shared/qmk-settings-tapping-term'
import { FINGER_LIST, type FingerType } from '../../../shared/kle/kle-ergonomics'
import type { TypingKeymapSnapshot } from '../../../shared/types/typing-analytics'
import {
  fetchBigramAggregateForRange,
  fetchDurationCellsForRange,
  fetchMatrixHeatmapAllLayers,
  listLayerUsageForScope,
  listMatrixCellsForScope,
} from '../../components/analyze/analyze-fetch'
import { ALL_PAIRS_LIMIT } from '../../components/analyze/analyze-constants'
import { mergeLayerHeatmaps } from '../../components/analyze/analyze-csv-builders'
import { aggregateErgonomics, ROW_ORDER } from '../../components/analyze/analyze-ergonomics'
import { aggregateFingerPairs, buildKeycodeFingerMap } from '../../components/analyze/analyze-bigram-finger'
import { parseBigramId } from '../../components/analyze/analyze-bigram-heatmap'
import { classifySfbFromPairs } from '../../components/analyze/analyze-typing-profile'
import { aggregateLayerActivations, aggregateLayerKeystrokes } from '../../components/analyze/analyze-layer-usage'
import { analyzeTappingTerm } from '../../components/analyze/analyze-tapping-term'
import {
  selectTapHoldDurationCells,
  selectTapHoldMatrixCells,
  tapHoldPositionKeys,
} from '../../components/analyze/analyze-tapping-term-cells'
import { sumDurationTotals } from '../../components/analyze/analyze-duration'
import { optionalInt, parseLimit, round } from './args'
import type { McpToolContext } from './context'
import {
  analyticsQuery,
  describeQuery,
  fetchSnapshot,
  fingerOverrides,
  NO_FILTERS,
  requireSnapshot,
  snapshotKeys,
  type AnalyticsQuery,
} from './analytics-inputs'

function snapshotQmkId(snapshot: TypingKeymapSnapshot, layer: number, row: number, col: number): string | null {
  return snapshot.keymap[layer]?.[row]?.[col] ?? null
}

/** Keys listed per layer by default and at most. */
export const HEATMAP_TOP_KEYS = 30
export const HEATMAP_MAX_KEYS = 200

export async function getKeyHeatmap(args: unknown, context: McpToolContext): Promise<unknown> {
  const query = analyticsQuery(args, context)
  const onlyLayer = optionalInt(query.args, 'layer', 0, 31)
  const limit = parseLimit(query.args, HEATMAP_TOP_KEYS, HEATMAP_MAX_KEYS)
  const snapshot = await requireSnapshot(query)
  const { uid, scope, range } = query
  const byLayer = onlyLayer === undefined
    ? await fetchMatrixHeatmapAllLayers(uid, snapshot, range.fromMs, range.toMs, scope, ...NO_FILTERS)
    : { [onlyLayer]: await window.vialAPI.typingAnalyticsGetMatrixHeatmapForRange(
      uid, onlyLayer, range.fromMs, range.toMs, scope, ...NO_FILTERS,
    ) }
  const layers = Object.entries(byLayer)
    .map(([layerText, cells]) => {
      const layer = Number(layerText)
      const keys = Object.entries(cells)
        .filter(([, cell]) => cell.total > 0)
        .map(([pos, cell]) => {
          const [row, col] = pos.split(',').map(Number)
          return { row, col, keycode: snapshotQmkId(snapshot, layer, row, col), count: cell.total, tap: cell.tap, hold: cell.hold }
        })
        .sort((a, b) => b.count - a.count)
      return { layer, total: keys.reduce((sum, k) => sum + k.count, 0), keyCount: keys.length, keys: keys.slice(0, limit) }
    })
    .filter((l) => onlyLayer !== undefined || l.total > 0)
  return { ...describeQuery(query), layers }
}

/** Bigrams under this many samples are left out of the slowest list. */
export const SLOW_BIGRAM_MIN_COUNT = 20
export const BIGRAMS_SHOWN = 20
export const BIGRAMS_MAX = 100

interface FingerInputs {
  fingers: Map<number, FingerType>
  snapshot: TypingKeymapSnapshot | null
}

async function bigramFingerInputs(query: AnalyticsQuery): Promise<FingerInputs> {
  const [snapshot, overrides] = await Promise.all([
    fetchSnapshot(query.uid, query.range),
    fingerOverrides(query.uid),
  ])
  const fingers = snapshot
    ? buildKeycodeFingerMap(snapshot, snapshotKeys(snapshot), overrides, snapshot.vialProtocol)
    : new Map<number, FingerType>()
  return { fingers, snapshot }
}

async function fetchTopBigrams(query: AnalyticsQuery) {
  const result = await fetchBigramAggregateForRange(
    query.uid, query.scope, query.range.fromMs, query.range.toMs, 'top', { limit: ALL_PAIRS_LIMIT }, ...NO_FILTERS,
  )
  return result.view === 'top' ? result : { entries: [], truncated: false, observedRolloverRatio: null }
}

export async function getBigramStats(args: unknown, context: McpToolContext): Promise<unknown> {
  const query = analyticsQuery(args, context)
  const limit = parseLimit(query.args, BIGRAMS_SHOWN, BIGRAMS_MAX)
  const [bigrams, { fingers, snapshot }] = await Promise.all([fetchTopBigrams(query), bigramFingerInputs(query)])
  const describe = (entry: (typeof bigrams.entries)[number]) => {
    const pair = parseBigramId(entry.ngramId)
    return {
      keys: pair ? [serialize(pair.prev), serialize(pair.curr)] : null,
      fingers: pair ? [fingers.get(pair.prev) ?? null, fingers.get(pair.curr) ?? null] : null,
      count: entry.count,
      avgIntervalMs: round(entry.avgIki, 1),
    }
  }
  const most = bigrams.entries.slice(0, limit)
  const slowest = bigrams.entries
    .filter((e) => e.count >= SLOW_BIGRAM_MIN_COUNT && e.avgIki !== null)
    .sort((a, b) => (b.avgIki ?? 0) - (a.avgIki ?? 0))
    .slice(0, limit)
  // The pairs' keycodes are numbers under the protocol the keymap was
  // recorded with.
  const [mostFrequent, slowestOut] = withSerializeProtocol(
    snapshot?.vialProtocol, () => [most.map(describe), slowest.map(describe)],
  )
  return { ...describeQuery(query), distinctPairsTruncated: bigrams.truncated, mostFrequent, slowest: slowestOut }
}

function shares<K extends string>(counts: Record<K, number>, total: number): Record<K, number | null> {
  const out = {} as Record<K, number | null>
  for (const key of Object.keys(counts) as K[]) out[key] = round(total > 0 ? counts[key] / total : null)
  return out
}

export async function getErgonomics(args: unknown, context: McpToolContext): Promise<unknown> {
  const query = analyticsQuery(args, context)
  const [snapshot, overrides, bigrams] = await Promise.all([
    requireSnapshot(query),
    fingerOverrides(query.uid),
    fetchTopBigrams(query),
  ])
  const byLayer = await fetchMatrixHeatmapAllLayers(
    query.uid, snapshot, query.range.fromMs, query.range.toMs, query.scope, ...NO_FILTERS,
  )
  const keys = snapshotKeys(snapshot)
  const ergonomics = aggregateErgonomics(mergeLayerHeatmaps(byLayer), keys, overrides)
  const fingers = buildKeycodeFingerMap(snapshot, keys, overrides, snapshot.vialProtocol)
  const pairs = aggregateFingerPairs(bigrams.entries, fingers)
  const sfb = classifySfbFromPairs(pairs)
  const sfbByFinger = FINGER_LIST
    .map((finger) => ({ finger, count: pairs.get(`${finger}_${finger}`)?.count ?? 0 }))
    .filter((f) => f.count > 0)
    .sort((a, b) => b.count - a.count)
  const rows = {} as Record<(typeof ROW_ORDER)[number], number>
  for (const row of ROW_ORDER) rows[row] = ergonomics.row[row]
  return {
    ...describeQuery(query),
    keystrokes: ergonomics.total,
    fingerShare: shares(ergonomics.finger, ergonomics.total),
    handShare: shares(ergonomics.hand, ergonomics.total),
    rowShare: shares(rows, ergonomics.total),
    unmappedFingerShare: round(ergonomics.total > 0 ? ergonomics.unmappedFinger / ergonomics.total : null),
    sameFingerBigrams: {
      label: sfb.label,
      rate: round(sfb.rate),
      count: sfb.sfbCount,
      bigrams: sfb.totalCount,
      byFinger: sfbByFinger,
    },
  }
}

export async function getLayerUsage(args: unknown, context: McpToolContext): Promise<unknown> {
  const query = analyticsQuery(args, context)
  const { uid, scope, range } = query
  const [rows, cells, snapshot, settings] = await Promise.all([
    listLayerUsageForScope(uid, scope, range.fromMs, range.toMs, ...NO_FILTERS),
    listMatrixCellsForScope(uid, scope, range.fromMs, range.toMs, ...NO_FILTERS),
    fetchSnapshot(uid, range),
    window.vialAPI.pipetteSettingsGet(uid),
  ])
  const keystrokes = aggregateLayerKeystrokes(rows)
  const activations = snapshot ? aggregateLayerActivations(cells, snapshot) : new Map<number, number>()
  const layerCount = Math.max(snapshot?.layers ?? 0, ...[...keystrokes.keys(), ...activations.keys()].map((layer) => layer + 1))
  const names = settings?.layerNames ?? []
  return {
    ...describeQuery(query),
    layers: Array.from({ length: layerCount }, (_, layer) => ({
      layer,
      name: names[layer] || null,
      keystrokes: keystrokes.get(layer) ?? 0,
      // Presses of keys that switch to this layer (MO, LT held, TG, …);
      // null without a recorded keymap to tell which keys those are.
      activations: snapshot ? (activations.get(layer) ?? 0) : null,
    })),
  }
}

export const TAPPING_TERM_CAVEAT = 'This is an estimate from typing data, not a safety guarantee.'

export async function getTappingTermAnalysis(args: unknown, context: McpToolContext): Promise<unknown> {
  // As the Analyze card: duration data is read for this machine only.
  const query = analyticsQuery(args, context, { fixedScope: 'own' })
  const snapshot = await requireSnapshot(query)
  const [durationCells, matrixCells] = await Promise.all([
    fetchDurationCellsForRange(query.uid, query.scope, query.range.fromMs, query.range.toMs, ...NO_FILTERS),
    listMatrixCellsForScope(query.uid, query.scope, query.range.fromMs, query.range.toMs, ...NO_FILTERS),
  ])
  const positions = tapHoldPositionKeys(snapshot)
  const totals = sumDurationTotals(selectTapHoldDurationCells(positions, durationCells))
  const presses = selectTapHoldMatrixCells(positions, matrixCells)
    .reduce((acc, cell) => ({ tap: acc.tap + cell.tap, hold: acc.hold + cell.hold }), { tap: 0, hold: 0 })
  const keyboard = context.keyboard()
  const term = keyboard?.state.uid === query.uid
    ? resolveTappingTerm(keyboard.state.qmkSettingsValues)
    : { termMs: DEFAULT_TAPPING_TERM_MS, reported: false }
  const advice = analyzeTappingTerm(totals.hist, term.termMs)
  return {
    ...describeQuery(query),
    caveat: TAPPING_TERM_CAVEAT,
    // false: the keyboard's keymap is not shown or it does not report
    // TAPPING_TERM, and QMK's default was assumed.
    currentTermReported: term.reported,
    tapHoldKeys: positions.size,
    durationSamples: totals.samples,
    tapPresses: presses.tap,
    holdPresses: presses.hold,
    ...advice,
  }
}
