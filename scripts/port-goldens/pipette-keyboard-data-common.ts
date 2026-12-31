// SPDX-License-Identifier: GPL-2.0-or-later
// Shared parts of the recording scripts of src-tauri/crates/pipette-keyboard-data.

import { writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { createElement } from 'react'
import { renderToString } from 'react-dom/server'

export const ROOT = resolve(import.meta.dirname, '../..')
export const CRATE = join(ROOT, 'src-tauri/crates/pipette-keyboard-data')
export const FIXTURES = join(CRATE, 'tests/fixtures')

export function write(name: string, value: unknown): void {
  writeFileSync(join(FIXTURES, name), `${JSON.stringify(value)}\n`)
}

/** The value of `run`, or that it threw. */
export function attempt<T>(run: () => T): { ok: T } | { error: true } {
  try {
    return { ok: run() }
  } catch {
    return { error: true }
  }
}

/** A hook's functions, taken from a server render. */
export function renderHook<T>(hook: () => T): T {
  let result: T | undefined
  renderToString(
    createElement(() => {
      result = hook()
      return null
    }),
  )
  return result as T
}

export const FIXED_NOW = Date.UTC(2026, 6, 31, 15, 30, 45, 123)

/** Makes `new Date()` and `Date.now()` answer `now`. */
export function fixClock(now: number = FIXED_NOW): void {
  const RealDate = Date
  class FixedDate extends RealDate {
    constructor(...args: unknown[]) {
      if (args.length === 0) super(now)
      else super(args[0] as number)
    }

    static override now(): number {
      return now
    }
  }
  globalThis.Date = FixedDate as DateConstructor
}
