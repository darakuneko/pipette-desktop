// SPDX-License-Identifier: GPL-2.0-or-later
// The common inputs of the MCP analytics tools. Every analytics read goes
// through the Analyze fetch helpers (analyze-fetch.ts) with the app,
// typing-test and run filters empty: the tools answer for all typing and
// never name an app, a material or a run.

import type { DeviceScope } from '../../../shared/types/analyze-filters'
import type { FingerType } from '../../../shared/kle/kle-ergonomics'
import type { KeyboardLayout, KleKey } from '../../../shared/kle/types'
import type { TypingKeymapSnapshot } from '../../../shared/types/typing-analytics'
import type { RangeMs } from '../../components/analyze/analyze-types'
import { asArgs, parseDeviceScope, parseRange, resolveUid, type Args } from './args'
import type { McpToolContext } from './context'

/** The app / typing-test / run filters: always empty (see the module
 *  comment). Spread into the fetch helpers' trailing parameters. */
export const NO_FILTERS: [string[], string[], string[]] = [[], [], []]

export interface AnalyticsQuery {
  args: Args
  uid: string
  range: RangeMs
  scope: DeviceScope
}

export function analyticsQuery(
  rawArgs: unknown,
  context: McpToolContext,
  options: { fixedScope?: DeviceScope; defaultRange?: string } = {},
): AnalyticsQuery {
  const args = asArgs(rawArgs)
  return {
    args,
    uid: resolveUid(args, context),
    range: parseRange(args, context, options.defaultRange),
    scope: options.fixedScope ?? parseDeviceScope(args),
  }
}

/** The output's description of the query. */
export function describeQuery(query: AnalyticsQuery): Record<string, unknown> {
  return {
    uid: query.uid,
    from: new Date(query.range.fromMs).toISOString(),
    to: new Date(query.range.toMs).toISOString(),
    deviceScope: query.scope,
  }
}

/** The keymap snapshot recorded for the range: the keycodes and layout
 *  the counts were typed on; null when none was. */
export function fetchSnapshot(uid: string, range: RangeMs): Promise<TypingKeymapSnapshot | null> {
  return window.vialAPI.typingAnalyticsGetKeymapSnapshotForRange(uid, range.fromMs, range.toMs)
}

/** `fetchSnapshot` for the query, required. */
export async function requireSnapshot(query: AnalyticsQuery): Promise<TypingKeymapSnapshot> {
  const snapshot = await fetchSnapshot(query.uid, query.range)
  if (!snapshot) throw new Error('No keymap was recorded for this keyboard in the range, so per-key data has no layout.')
  return snapshot
}

export function snapshotKeys(snapshot: TypingKeymapSnapshot): KleKey[] {
  return (snapshot.layout as KeyboardLayout | null)?.keys ?? []
}

/** The user's finger assignments for the keyboard (Analyze settings). */
export async function fingerOverrides(uid: string): Promise<Record<string, FingerType>> {
  const settings = await window.vialAPI.pipetteSettingsGet(uid)
  return settings?.analyze?.fingerAssignments ?? {}
}
