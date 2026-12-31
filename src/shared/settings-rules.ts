// SPDX-License-Identifier: GPL-2.0-or-later
// The shape of a stored JSON file as a tree of rules. A value, or an entry of
// a collection, that does not follow its rule is judged by itself: a read
// leaves only it out, and a write keeps it in the file.
//
// Stored objects are copied by spreads and `Object.fromEntries`, which keep an
// own `__proto__` key of `JSON.parse`; assigning that key would not.

import { isRecord } from './vil-file'

type Check = (value: unknown) => boolean
type EntryCheck = (key: string, value: unknown) => boolean

export type RuleFields = Readonly<Record<string, Rule>>

export type Rule =
  /** The value as a whole. */
  | { kind: 'field'; check: Check }
  /** `null`, or an object whose named keys each follow their rule. Other keys
   *  are not judged. */
  | { kind: 'section'; fields: RuleFields }
  /** An array whose items say by their place what they belong to; an invalid
   *  one reads as `''`. */
  | { kind: 'names'; check: Check }
  /** `null`, or an array without fixed places. */
  | { kind: 'list'; check: Check }
  /** `null`, or an object used as a map. */
  | { kind: 'map'; check: EntryCheck }
  /** `null`, or an array of records identified by `date`, whose `name` the
   *  user can clear. */
  | { kind: 'records'; check: Check }

export const field = (check: Check): Rule => ({ kind: 'field', check })
export const section = <F extends RuleFields>(fields: F): { kind: 'section'; fields: F } => ({ kind: 'section', fields })
export const names = (check: Check): Rule => ({ kind: 'names', check })
export const list = (check: Check): Rule => ({ kind: 'list', check })
export const map = (check: EntryCheck): Rule => ({ kind: 'map', check })
export const records = (check: Check): Rule => ({ kind: 'records', check })

/** `object[key]`, never an inherited property. */
export function own<T>(object: Readonly<Record<string, T>>, key: string): T | undefined {
  return Object.hasOwn(object, key) ? object[key] : undefined
}

/** Whether `value` is valid all through. `undefined` counts as absent. */
export function accepts(rule: Rule, value: unknown): boolean {
  if (value === undefined) return true
  switch (rule.kind) {
    case 'field':
      return rule.check(value)
    case 'section':
      return value === null || (isRecord(value) && Object.entries(value).every(([key, item]) => {
        const sub = own(rule.fields, key)
        return !sub || accepts(sub, item)
      }))
    case 'names':
      return Array.isArray(value) && value.every((item) => rule.check(item))
    case 'list':
    case 'records':
      return value === null || (Array.isArray(value) && value.every((item) => rule.check(item)))
    case 'map':
      return value === null || (isRecord(value) && Object.entries(value).every(([key, item]) => rule.check(key, item)))
  }
}

/** `value` without what is invalid; `undefined` when none of it can be read. */
export function readable(rule: Rule, value: unknown): unknown {
  if (value === undefined) return undefined
  switch (rule.kind) {
    case 'field':
      return rule.check(value) ? value : undefined
    case 'section':
      if (value === null) return null
      if (!isRecord(value)) return undefined
      return Object.fromEntries(Object.entries(value).flatMap(([key, item]) => {
        const sub = own(rule.fields, key)
        const read = sub ? readable(sub, item) : item
        return read === undefined ? [] : [[key, read]]
      }))
    case 'names':
      return Array.isArray(value) ? value.map((item) => (rule.check(item) ? item : '')) : undefined
    case 'list':
    case 'records':
      if (value === null) return null
      return Array.isArray(value) ? value.filter((item) => rule.check(item)) : undefined
    case 'map':
      if (value === null) return null
      if (!isRecord(value)) return undefined
      return Object.fromEntries(Object.entries(value).filter(([key, item]) => rule.check(key, item)))
  }
}

function sameValue(a: unknown, b: unknown): boolean {
  if (a === b) return true
  if (Array.isArray(a)) return Array.isArray(b) && a.length === b.length && a.every((item, i) => sameValue(item, b[i]))
  if (!isRecord(a) || !isRecord(b)) return false
  const keys = Object.keys(a)
  return keys.length === Object.keys(b).length
    && keys.every((key) => Object.hasOwn(b, key) && sameValue(a[key], b[key]))
}

/** `next` with the items of `stored` that `isUnread` picks put back, each at
 *  its place where `next` is long enough. */
function putBack<T>(stored: readonly T[], next: readonly T[], isUnread: (item: T) => boolean): T[] {
  const out: T[] = []
  let taken = 0
  stored.forEach((item, at) => {
    if (!isUnread(item)) return
    while (out.length < at && taken < next.length) out.push(next[taken++])
    out.push(item)
  })
  return out.concat(next.slice(taken))
}

/** What of a stored value a reader cannot see, or `undefined` for nothing. */
export function unread(rule: Rule, stored: unknown): unknown {
  if (readable(rule, stored) === undefined) return stored
  if (rule.kind === 'field') return undefined
  const rest = keepUnread(rule, stored, rule.kind === 'section' || rule.kind === 'map' ? {} : [])
  return Object.keys(rest ?? {}).length > 0 ? rest : undefined
}

/** A record as `next` rewrites it: what `next` leaves out stays, also inside a
 *  nested object both have. A left-out `name` is one the user cleared. */
function keepRecordKeys(stored: Record<string, unknown>, next: Record<string, unknown>): Record<string, unknown> {
  const kept = Object.entries(stored).flatMap(([key, value]): [string, unknown][] => {
    const given = own(next, key)
    if (given === undefined) return key === 'name' ? [] : [[key, value]]
    if (!isRecord(given) || !isRecord(value)) return []
    const missing = Object.entries(value).filter(([inner]) => !Object.hasOwn(given, inner))
    return [[key, Object.fromEntries([...Object.entries(given), ...missing])]]
  })
  return Object.fromEntries([...Object.entries(next), ...kept])
}

/** The value to store when a writer replaces `stored` by `next`: what the
 *  writer could not read stays. A writer that fills in defaults passes them as
 *  `fallback`, so that a default it shows for an unreadable value does not
 *  replace that value. */
export function keepUnread(rule: Rule, stored: unknown, next: unknown, fallback?: unknown): unknown {
  if (stored === undefined) return next
  if (fallback !== undefined && readable(rule, stored) === undefined && sameValue(next, fallback)) return stored
  switch (rule.kind) {
    case 'field':
      return next
    case 'section': {
      if (!isRecord(stored) || !isRecord(next)) return next
      const given = Object.entries(next).map(([key, value]): [string, unknown] => {
        const sub = own(rule.fields, key)
        if (!sub || value === undefined) return [key, value]
        const shown = isRecord(fallback) ? own(fallback, key) : undefined
        return [key, keepUnread(sub, own(stored, key), value, shown)]
      })
      // A readable known key that `next` leaves out is cleared.
      const left = Object.entries(stored).flatMap(([key, value]): [string, unknown][] => {
        if (own(next, key) !== undefined) return []
        const sub = own(rule.fields, key)
        const rest = sub ? unread(sub, value) : value
        return rest === undefined ? [] : [[key, rest]]
      })
      return Object.fromEntries([...given, ...left])
    }
    case 'names':
      if (!Array.isArray(stored) || !Array.isArray(next)) return next
      return next.map((item, i) => (item === '' && i < stored.length && !rule.check(stored[i]) ? stored[i] : item))
    case 'list':
      if (!Array.isArray(stored) || !Array.isArray(next)) return next
      return putBack(stored, next, (item) => !rule.check(item))
    case 'map': {
      if (!isRecord(stored) || !isRecord(next)) return next
      const isUnread = ([key, value]: [string, unknown]): boolean => !rule.check(key, value) && !Object.hasOwn(next, key)
      return Object.fromEntries(putBack(Object.entries(stored), Object.entries(next), isUnread))
    }
    case 'records': {
      if (!Array.isArray(stored) || !Array.isArray(next)) return next
      // Records that share a date cannot be told apart: null.
      const held = new Map<unknown, unknown>()
      for (const item of stored) {
        if (!rule.check(item) || !isRecord(item)) continue
        held.set(item.date, held.has(item.date) ? null : item)
      }
      const rewritten = next.map((item) => {
        const before = isRecord(item) ? held.get(item.date) : undefined
        return isRecord(item) && isRecord(before) ? keepRecordKeys(before, item) : item
      })
      return putBack(stored, rewritten, (item) => !rule.check(item))
    }
  }
}
