// SPDX-License-Identifier: GPL-2.0-or-later
// Reading the arguments MCP clients send. The sidecar declares each
// tool's JSON Schema, but the page checks again: a bad value is an error
// naming the argument, never a silent default.

import type { DeviceScope } from '../../../shared/types/analyze-filters'
import type { RangeMs } from '../../components/analyze/analyze-types'
import { parseLocalDate, shiftLocalDate, toLocalDate } from '../../components/analyze/analyze-streak-goal'
import type { McpToolContext } from './context'

export type Args = Record<string, unknown>

export function asArgs(args: unknown): Args {
  if (args === null || args === undefined) return {}
  if (typeof args !== 'object' || Array.isArray(args)) throw new Error('arguments must be an object')
  return args as Args
}

export function optionalString(args: Args, name: string): string | undefined {
  const value = args[name]
  if (value === undefined || value === null) return undefined
  if (typeof value !== 'string' || value.length === 0) throw new Error(`${name} must be a non-empty string`)
  return value
}

export function optionalInt(args: Args, name: string, min: number, max: number): number | undefined {
  const value = args[name]
  if (value === undefined || value === null) return undefined
  if (typeof value !== 'number' || !Number.isInteger(value) || value < min || value > max) {
    throw new Error(`${name} must be an integer from ${min} to ${max}`)
  }
  return value
}

/** `name` as an integer from 0 to `max - 1`; missing is an error naming
 *  `what`. */
export function requiredInt(args: Args, name: string, max: number, what = name): number {
  const value = optionalInt(args, name, 0, max - 1)
  if (value === undefined) throw new Error(`${what} is required`)
  return value
}

/** `name` as an integer from `min` to `max`; missing is an error. */
export function requiredIntIn(args: Args, name: string, min: number, max: number): number {
  const value = optionalInt(args, name, min, max)
  if (value === undefined) throw new Error(`${name} is required`)
  return value
}

export function optionalBool(args: Args, name: string): boolean | undefined {
  const value = args[name]
  if (value === undefined || value === null) return undefined
  if (typeof value !== 'boolean') throw new Error(`${name} must be true or false`)
  return value
}

export function requiredBool(args: Args, name: string): boolean {
  const value = optionalBool(args, name)
  if (value === undefined) throw new Error(`${name} is required`)
  return value
}

/** The keyboard the analytics are read for: `uid`, else the one whose
 *  keymap Pipette is showing. */
export function resolveUid(args: Args, context: McpToolContext): string {
  const uid = optionalString(args, 'uid')
  if (uid) return uid
  const keyboard = context.keyboard()
  if (!keyboard) throw new Error("uid is required while no keyboard's keymap is shown in Pipette (see list_keyboards)")
  return keyboard.state.uid
}

const PRESET_DAYS: Readonly<Record<string, number>> = { '7d': 7, '30d': 30, '90d': 90 }
const ISO_DATE = /^\d{4}-\d{2}-\d{2}$/

/** Local midnight of `YYYY-MM-DD`; `null` for anything else, including a
 *  date the calendar does not have (`2026-02-30` would roll over). */
function localDayStart(date: unknown): number | null {
  if (typeof date !== 'string' || !ISO_DATE.test(date)) return null
  const parsed = parseLocalDate(date)
  if (!parsed || toLocalDate(parsed.getTime()) !== date) return null
  return parsed.getTime()
}

/** `range`: `7d` / `30d` / `90d` / `all`, or `{since, until}` local dates
 *  (both inclusive; `until` defaults to today). The default is `30d`. A
 *  preset covers whole local days, today included, so the daily rows and
 *  the queries by time cover the same window. */
export function parseRange(args: Args, context: McpToolContext, fallback = '30d'): RangeMs {
  const now = context.now()
  const range = args.range ?? fallback
  if (typeof range === 'string') {
    if (range === 'all') return { fromMs: 0, toMs: now }
    const days = PRESET_DAYS[range]
    if (days === undefined) throw new Error('range must be 7d, 30d, 90d, all or {since, until}')
    const fromMs = localDayStart(shiftLocalDate(toLocalDate(now), -(days - 1)))
    if (fromMs === null) throw new Error('range could not be resolved')
    return { fromMs, toMs: now }
  }
  if (typeof range !== 'object' || range === null || Array.isArray(range)) {
    throw new Error('range must be 7d, 30d, 90d, all or {since, until}')
  }
  const { since, until } = range as Record<string, unknown>
  const fromMs = localDayStart(since)
  if (fromMs === null) throw new Error('range.since must be a YYYY-MM-DD date')
  let toMs = now
  if (until !== undefined) {
    const untilStart = localDayStart(until)
    if (untilStart === null) throw new Error('range.until must be a YYYY-MM-DD date')
    const nextDay = new Date(untilStart)
    nextDay.setDate(nextDay.getDate() + 1)
    toMs = Math.min(nextDay.getTime(), now)
  }
  if (fromMs >= toMs) throw new Error('range.since must be before range.until and not in the future')
  return { fromMs, toMs }
}

/** `device_scope`: `all` (every synced machine, the default) or `own`
 *  (this machine only). */
export function parseDeviceScope(args: Args): DeviceScope {
  const scope = args.device_scope ?? 'all'
  if (scope !== 'all' && scope !== 'own') throw new Error('device_scope must be all or own')
  return scope
}

/** `limit`: how many entries a ranked list returns. */
export function parseLimit(args: Args, fallback: number, max: number): number {
  return optionalInt(args, 'limit', 1, max) ?? fallback
}

/** Rounds a ratio or a rate for output: four significant decimals keep
 *  the answer short. */
export function round(value: number | null | undefined, digits = 4): number | null {
  if (value === null || value === undefined || !Number.isFinite(value)) return null
  const scale = 10 ** digits
  return Math.round(value * scale) / scale
}
