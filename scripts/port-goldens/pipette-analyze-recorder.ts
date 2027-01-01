// SPDX-License-Identifier: GPL-2.0-or-later
// Records every call of the wrapped Analyze functions while the scenarios and
// the renderer's own Analyze tests run, for the goldens of pipette-analyze.

import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { createInstance } from 'i18next'
import english from '../../src-tauri/crates/pipette-ui/locales/english.json'

const { name: _name, version: _version, ...translations } = english as Record<string, unknown>

export const i18n = createInstance()
void i18n.init({
  resources: { 'builtin:en': { translation: translations } },
  lng: 'builtin:en',
  keySeparator: '.',
  interpolation: { escapeValue: false },
})

export const realT = (key: string, options?: Record<string, unknown>): string => i18n.t(key, options) as string

/** Functions whose translator argument is swapped for the real one. */
const TRANSLATED = new Set([
  'toKeystrokesItems',
  'toWpmItems',
  'toSessionsItems',
  'buildDeviceLabel',
  'buildPeriodLabel',
  'buildFilterConditionLabels',
  'specificsFor',
])

/** Functions whose callback names a layer; recorded with a fixed one. */
const LAYER_NAMED = new Set(['buildLayerBars', 'buildLayerBarsFromCounts'])

export interface Entry {
  module: string
  fn: string
  tz: string
  protocol: number
  keyboard: unknown
  args: unknown
  result: unknown
}

interface Session {
  protocol: number
  keyboard: unknown
  entries: Entry[]
  seen: Set<string>
  counts: Map<string, number>
  replaying: boolean
}

const holder = globalThis as unknown as { __goldenSession?: Session }
const session: Session = (holder.__goldenSession ??= {
  protocol: 6,
  keyboard: null,
  entries: [],
  seen: new Set(),
  counts: new Map(),
  replaying: false,
})

/** The calls kept of one function by one test file. */
const MAX_PER_FUNCTION = 90
const MAX_ENTRY_BYTES = 40_000

const TWO_DAYS_MS = 2 * 86_400_000

/** Whether a call holds a time taken from the clock of this run, which a
 * second run would not record again. */
function readsTheClock(text: string): boolean {
  const started = performance.timeOrigin
  const times = text.match(/(?<![\d.])\d{13}(?![\d])|\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z/g) ?? []
  return times.some((t) => Math.abs((t.includes('T') ? Date.parse(t) : Number(t)) - started) < TWO_DAYS_MS)
}

/** JSON cannot hold maps, sets or non-finite numbers, so they are tagged. */
export function encode(value: unknown): unknown {
  if (typeof value === 'number') return Number.isFinite(value) ? value : { $num: String(value) }
  if (typeof value === 'function') return { $fn: true }
  if (value instanceof Map) return { $map: [...value].map(([k, v]) => [encode(k), encode(v)]) }
  if (value instanceof Set) return { $set: [...value].map(encode) }
  if (value instanceof Date) return { $date: encode(value.getTime()) }
  if (Array.isArray(value)) return value.map((v) => (v === undefined ? null : encode(v)))
  if (value !== null && typeof value === 'object') {
    return Object.fromEntries(
      Object.entries(value).filter(([, v]) => v !== undefined).map(([k, v]) => [k, encode(v)]),
    )
  }
  return value
}

export function record(module: string, fn: string, args: unknown, result: unknown, keep = false): void {
  const entry: Entry = {
    module,
    fn,
    tz: process.env.TZ ?? '',
    protocol: session.protocol,
    keyboard: session.keyboard,
    args,
    result: result === undefined ? null : encode(result),
  }
  const text = JSON.stringify(entry)
  if (session.seen.has(text) || readsTheClock(text)) return
  const name = `${module}.${fn}`
  const count = session.counts.get(name) ?? 0
  if (!keep && (count >= MAX_PER_FUNCTION || text.length > MAX_ENTRY_BYTES)) return
  session.seen.add(text)
  session.counts.set(name, count + 1)
  session.entries.push(JSON.parse(text) as Entry)
}

export function wrap<F extends (...args: never[]) => unknown>(module: string, fn: string, original: F): F {
  const call = original as unknown as (...args: unknown[]) => unknown
  return function wrapped(this: unknown, ...args: unknown[]): unknown {
    if (module === 'keycodes') {
      const value = call.apply(this, args)
      if (fn === 'setProtocol') session.protocol = args[0] as number
      else {
        session.keyboard = encode(args[0])
        session.protocol = (args[0] as { vialProtocol: number }).vialProtocol
      }
      return value
    }
    let replayArgs = args
    if (TRANSLATED.has(fn)) replayArgs = args.map((a) => (typeof a === 'function' ? realT : a))
    else if (LAYER_NAMED.has(fn)) {
      replayArgs = args.map((a) => (typeof a === 'function' ? (layer: number) => `Layer ${layer}` : a))
    } else if (args.some((a) => typeof a === 'function')) return call.apply(this, args)
    // Encoded before the call, which may change an argument. The export
    // context's snapshot does not change the lines and is large.
    const encoded = encode(
      fn === 'specificsFor' ? args.map((a) => (typeof a === 'object' && a !== null ? { ...a, snapshot: null } : a)) : args,
    )
    const protocol = session.protocol
    const value = call.apply(this, args)
    if (value instanceof Promise) return value
    let recorded = value
    if (replayArgs !== args) recorded = call.apply(this, replayArgs)
    session.protocol = protocol
    record(module, fn, encoded, recorded)
    return value
  } as unknown as F
}

export function flush(): void {
  const dir = process.env.PIPETTE_GOLDEN_DIR
  if (dir === undefined || session.entries.length === 0) return
  writeFileSync(join(dir, `${process.pid}-${Math.random().toString(36).slice(2)}.json`), JSON.stringify(session.entries))
  session.entries = []
}
