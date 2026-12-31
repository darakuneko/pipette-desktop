// SPDX-License-Identifier: GPL-2.0-or-later
// The rule tree of a stored file: what a rule accepts, what a read keeps,
// and what of the stored value a write holds on to.

import { describe, expect, it } from 'vitest'
import { accepts, field, keepUnread, list, map, names, readable, records, section, type Rule } from '../settings-rules'

const isText = (v: unknown): boolean => typeof v === 'string'
const isNumber = (v: unknown): boolean => typeof v === 'number'
const isRun = (v: unknown): boolean =>
  typeof v === 'object' && v !== null && typeof (v as { date?: unknown }).date === 'string'

const PANE = section({ mode: field(isText), inner: section({ size: field(isNumber) }) })

describe('accepts', () => {
  it.each<[string, Rule, unknown, unknown]>([
    ['field', field(isNumber), 1, '1'],
    ['section', PANE, { mode: 'a', other: 1, inner: null }, { inner: { size: 'x' } }],
    ['names', names(isText), ['a', ''], ['a', 1]],
    ['list', list(isText), null, ['a', 1]],
    ['map', map((k, v) => k !== 'bad' && isNumber(v)), { a: 1 }, { bad: 1 }],
    ['records', records(isRun), [{ date: 'd' }], [{}]],
  ])('%s takes a valid value and an absent one only', (_kind, rule, valid, invalid) => {
    expect(accepts(rule, valid)).toBe(true)
    expect(accepts(rule, undefined)).toBe(true)
    expect(accepts(rule, invalid)).toBe(false)
  })

  it('refuses null and non-arrays for names, and arrays as a section or a map', () => {
    expect(accepts(names(isText), null)).toBe(false)
    expect(accepts(PANE, [])).toBe(false)
    expect(accepts(map(() => true), [])).toBe(false)
  })
})

describe('readable', () => {
  it('leaves out only what is invalid', () => {
    expect(readable(field(isNumber), 'x')).toBeUndefined()
    expect(readable(PANE, { mode: 1, other: 2, inner: { size: 'x', more: 3 } })).toEqual({ other: 2, inner: { more: 3 } })
    expect(readable(names(isText), ['a', 1, 'c'])).toEqual(['a', '', 'c'])
    expect(readable(list(isText), ['a', 1, 'c'])).toEqual(['a', 'c'])
    expect(readable(map((_k, v) => isNumber(v)), { a: 'x', b: 2 })).toEqual({ b: 2 })
    expect(readable(records(isRun), [{ date: 'd' }, 5])).toEqual([{ date: 'd' }])
  })

  it('reads a value of the wrong shape as absent', () => {
    for (const rule of [PANE, names(isText), list(isText), map(() => true), records(isRun)]) {
      expect(readable(rule, 'x')).toBeUndefined()
    }
  })

  it('keeps null where the rule takes it', () => {
    expect(readable(PANE, null)).toBeNull()
    expect(readable(list(isText), null)).toBeNull()
    expect(readable(names(isText), null)).toBeUndefined()
  })
})

describe('keepUnread: section', () => {
  it('keeps unknown keys, and of a known key left out only what cannot be read', () => {
    const stored = { mode: 'a', gone: 1, inner: { size: 'x', extra: true } }
    expect(keepUnread(PANE, stored, {})).toEqual({ gone: 1, inner: { size: 'x', extra: true } })
    expect(keepUnread(PANE, { mode: 'a', inner: { size: 1 } }, { mode: undefined })).toEqual({})
  })

  it('keeps an unreadable value when the writer only filled in the default', () => {
    const defaults = { mode: 'def', inner: { size: 0 } }
    const stored = { mode: 7, inner: { size: 'x' } }
    expect(keepUnread(PANE, stored, { mode: 'def', inner: { size: 0 } }, defaults)).toEqual(stored)
    expect(keepUnread(PANE, stored, { mode: 'b', inner: { size: 2 } }, defaults)).toEqual({ mode: 'b', inner: { size: 2 } })
  })

  it('keeps an unreadable section whole under a default, and replaces it otherwise', () => {
    const defaults = { inner: { size: 0 } }
    expect(keepUnread(PANE, { inner: 'x' }, { inner: { size: 0 } }, defaults)).toEqual({ inner: 'x' })
    expect(keepUnread(PANE, { inner: 'x' }, { inner: { size: 1 } }, defaults)).toEqual({ inner: { size: 1 } })
  })

  it('writes the default over a value that can be read', () => {
    expect(keepUnread(PANE, { mode: 'a' }, { mode: 'def' }, { mode: 'def' })).toEqual({ mode: 'def' })
  })

  it('keeps an own __proto__ key and judges no inherited name', () => {
    const stored = JSON.parse('{"__proto__":{"a":1},"constructor":2}') as Record<string, unknown>
    const out = keepUnread(PANE, stored, { mode: 'b' })
    expect(JSON.stringify(out)).toBe('{"mode":"b","__proto__":{"a":1},"constructor":2}')
    expect(JSON.stringify(readable(PANE, stored))).toBe('{"__proto__":{"a":1},"constructor":2}')
  })
})

describe('keepUnread: collections', () => {
  it('keeps an unreadable name where the writer holds an empty one', () => {
    expect(keepUnread(names(isText), ['a', 1, 'c', 2], ['a', '', 'C', 'new'])).toEqual(['a', 1, 'C', 'new'])
  })

  it('puts unreadable list items back at their places', () => {
    expect(keepUnread(list(isText), ['a', 1, 'b', 2], ['b', 'c'])).toEqual(['b', 1, 'c', 2])
    expect(keepUnread(list(isText), [0, 'a', 1], [])).toEqual([0, 1])
    expect(keepUnread(list(isText), ['a', 1], null)).toBeNull()
  })

  it('puts unreadable map entries back unless the writer sets the key', () => {
    const rule = map((_k, v) => isNumber(v))
    expect(JSON.stringify(keepUnread(rule, { a: 1, b: 'x', c: 'y' }, { a: 2, c: 3, d: 4 }))).toBe('{"a":2,"b":"x","c":3,"d":4}')
  })

  it('keeps of a record what the writer left out, except a cleared name', () => {
    const rule = records(isRun)
    const stored = [
      { date: 'd1', name: 'n', wpm: 'x', extra: 1, nested: { a: 1, more: 2 } },
      { bad: true },
      { date: 'd2', extra: 2 },
    ]
    const next = [
      { date: 'd0' },
      { date: 'd1', wpm: undefined, name: undefined, nested: { a: 1 } },
    ]
    expect(JSON.parse(JSON.stringify(keepUnread(rule, stored, next)))).toEqual([
      { date: 'd0' },
      { bad: true },
      { date: 'd1', wpm: 'x', extra: 1, nested: { a: 1, more: 2 } },
    ])
  })

  it('keeps records that share a date apart', () => {
    const stored = [{ date: 'd', wpm: 1 }, { date: 'd', wpm: 2, extra: 9 }]
    expect(keepUnread(records(isRun), stored, stored.map((item) => ({ ...item })))).toEqual(stored)
  })

  it('takes a field as the writer gives it', () => {
    expect(keepUnread(field(isNumber), 'x', 2)).toBe(2)
  })
})
