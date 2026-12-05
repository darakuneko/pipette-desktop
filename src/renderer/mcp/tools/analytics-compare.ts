// SPDX-License-Identifier: GPL-2.0-or-later
// compare_layouts: the recorded typing placed on a candidate base layer,
// with the Layout Comparison metrics (src-tauri/crates/
// pipette-typing-analytics/src/layout_comparison.rs).
//
// That comparison takes character layouts, not keymaps: each recorded
// press's keycode gives a character through the source layout, and the
// target layout's keycode for that character is found where the
// snapshot's base layer has it. A candidate keymap is turned into such a
// target layout: the snapshot keycode at each position types the
// character of the candidate's keycode there, and every other keycode
// types nothing, so each character resolves to exactly the position the
// candidate puts it on.

import { findInnerKeycode } from '../../../shared/keycodes/keycodes'
import { withDeserializeProtocol } from '../../../shared/keycodes/with-protocol'
import { getForwardMap } from '../../../shared/keymap/layout-parse'
import type {
  LayoutComparisonInputLayout,
  LayoutComparisonTargetResult,
  TypingKeymapSnapshot,
} from '../../../shared/types/typing-analytics'
import { fetchLayoutComparisonForRange } from '../../components/analyze/analyze-fetch'
import { LAYOUT_COMPARISON_PHASE_1_METRICS } from '../../components/analyze/layout-comparison-metrics'
import { round, type Args } from './args'
import type { McpToolContext } from './context'
import { analyticsQuery, describeQuery, fingerOverrides, NO_FILTERS, requireSnapshot } from './analytics-inputs'

export const MAX_CANDIDATE_CHANGES = 512

interface Change {
  row: number
  col: number
  keycode: string
}

function parseChanges(args: Args, snapshot: TypingKeymapSnapshot): Change[] {
  const raw = args.changes
  if (!Array.isArray(raw) || raw.length === 0 || raw.length > MAX_CANDIDATE_CHANGES) {
    throw new Error(`changes must be a list of 1 to ${MAX_CANDIDATE_CHANGES} {row, col, keycode}`)
  }
  return raw.map((entry: unknown, i) => {
    const { row, col, keycode } = (entry ?? {}) as Record<string, unknown>
    if (typeof row !== 'number' || !Number.isInteger(row) || row < 0 || row >= snapshot.matrix.rows
      || typeof col !== 'number' || !Number.isInteger(col) || col < 0 || col >= snapshot.matrix.cols) {
      throw new Error(`changes[${i}]: row and col must be inside the ${snapshot.matrix.rows}x${snapshot.matrix.cols} matrix`)
    }
    if (typeof keycode !== 'string' || !findInnerKeycode(keycode)) {
      throw new Error(`changes[${i}]: keycode must be a QMK id such as KC_A`)
    }
    return { row, col, keycode }
  })
}

/** The target layout map of `changes` over the snapshot's base layer
 *  (see the module comment). Throws for a candidate that map cannot
 *  represent: a change at a position whose recorded keycode types no
 *  character, a change at any position of a keycode the base layer has
 *  more than once (only its first position is placed, so the others
 *  could not keep typing it), and a
 *  candidate that leaves one character at two positions. */
export function candidateLayoutMap(snapshot: TypingKeymapSnapshot, changes: readonly Change[]): Record<string, string> {
  const base = getForwardMap({ map: {} })
  const map: Record<string, string> = {}
  for (const qmkId of base.keys()) map[qmkId] = ''
  const changed = new Map(changes.map((c) => [`${c.row},${c.col}`, c.keycode]))
  const placed = new Map<string, string>()
  const charAt = new Map<string, string>()
  const errors: string[] = []
  withDeserializeProtocol(snapshot.vialProtocol, () => {
    const positionsOf = new Map<string, string[]>()
    ;(snapshot.keymap[0] ?? []).forEach((cols, row) => cols.forEach((recorded, col) => {
      const source = findInnerKeycode(recorded)?.qmkId
      if (source) positionsOf.set(source, [...(positionsOf.get(source) ?? []), `${row},${col}`])
    }))
    ;(snapshot.keymap[0] ?? []).forEach((cols, row) => {
      cols.forEach((recorded, col) => {
        const pos = `${row},${col}`
        const candidate = changed.get(pos)
        const source = findInnerKeycode(recorded)?.qmkId
        if (!source || !base.get(source)?.base) {
          if (candidate !== undefined) errors.push(`(${pos}) records ${recorded}, which types no character`)
          return
        }
        // The resolver finds a keycode at its first position only.
        const first = placed.get(source)
        if (first !== undefined) {
          if (candidate !== undefined) errors.push(`(${pos}) repeats ${source}, first at (${first})`)
          return
        }
        placed.set(source, pos)
        const repeats = positionsOf.get(source) ?? []
        if (candidate !== undefined && repeats.length > 1) {
          errors.push(`(${pos}) has ${source}, which is also at ${repeats.slice(1).map((p) => `(${p})`).join(', ')}`)
          return
        }
        const inner = findInnerKeycode(candidate ?? recorded)?.qmkId
        const char = (inner && base.get(inner)?.base) || ''
        map[source] = char
        if (!char) return
        const other = charAt.get(char)
        if (other !== undefined) errors.push(`(${other}) and (${pos}) both type ${JSON.stringify(char)}`)
        else charAt.set(char, pos)
      })
    })
  })
  if (errors.length > 0) {
    throw new Error(`changes cannot be compared (positions are row,col): ${errors.join('; ')}`)
  }
  return map
}

function summarize(target: LayoutComparisonTargetResult | undefined): unknown {
  if (!target) return null
  const roundAll = (shares: Partial<Record<string, number>> | undefined) =>
    shares ? Object.fromEntries(Object.entries(shares).map(([k, v]) => [k, round(v)])) : null
  return {
    placedKeystrokes: target.totalEvents,
    skipRate: round(target.skipRate),
    fingerLoad: roundAll(target.fingerLoad),
    handBalance: roundAll(target.handBalance),
    rowDistribution: roundAll(target.rowDist),
    homeRowStay: round(target.homeRowStay),
  }
}

export async function compareLayouts(rawArgs: unknown, context: McpToolContext): Promise<unknown> {
  const query = analyticsQuery(rawArgs, context)
  const [snapshot, overrides] = await Promise.all([requireSnapshot(query), fingerOverrides(query.uid)])
  const changes = parseChanges(query.args, snapshot)
  const source: LayoutComparisonInputLayout = { id: 'current', map: {} }
  const candidate: LayoutComparisonInputLayout = { id: 'candidate', map: candidateLayoutMap(snapshot, changes) }
  const result = await fetchLayoutComparisonForRange(query.uid, query.scope, query.range.fromMs, query.range.toMs, {
    source,
    targets: [source, candidate],
    metrics: [...LAYOUT_COMPARISON_PHASE_1_METRICS],
    fingerOverrides: overrides,
  }, ...NO_FILTERS)
  if (!result) throw new Error('No keymap was recorded for this keyboard in the range.')
  return {
    ...describeQuery(query),
    // Only base-layer (layer 0) typing is placed; the candidate is the
    // recorded base layer with `changes` applied.
    current: summarize(result.targets[0]),
    candidate: summarize(result.targets[1]),
  }
}
