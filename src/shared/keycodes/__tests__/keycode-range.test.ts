// SPDX-License-Identifier: GPL-2.0-or-later

import { describe, it, expect } from 'vitest'
import { isKeycodeValue, isMacroKeycodeValue } from '../keycode-range'
import { keycodesV5 } from '../keycodes-v5'
import { keycodesV6 } from '../keycodes-v6'

describe('isKeycodeValue', () => {
  it('accepts every 16-bit integer', () => {
    for (const v of [0, 0x7e45, 0xff00, 0xff01, 0xffff]) {
      expect(isKeycodeValue(v)).toBe(true)
    }
  })

  it('rejects numbers outside 16 bits, fractions and non-numbers', () => {
    for (const v of [-1, 0x10000, 0x12345, 0x17c00, 1.5, NaN, Infinity, '4', 'KC_A', null, undefined]) {
      expect(isKeycodeValue(v)).toBe(false)
    }
  })

  it('accepts every value above 16 bits in the v5 table', () => {
    const placeholders = Object.values(keycodesV5.kc).filter((v) => v > 0xffff)
    expect(placeholders.length).toBeGreaterThan(0)
    expect(placeholders.filter((v) => !isKeycodeValue(v))).toEqual([])
  })

  it('accepts only the v5 placeholder range above 16 bits', () => {
    expect(isKeycodeValue(0x99900)).toBe(true)
    expect(isKeycodeValue(0x99aff)).toBe(true)
    expect(isKeycodeValue(0x998ff)).toBe(false)
    expect(isKeycodeValue(0x99b00)).toBe(false)
  })

  it('needs no range above 16 bits for the v6 table', () => {
    expect(Object.values(keycodesV6.kc).filter((v) => v > 0xffff)).toEqual([])
  })
})

describe('isMacroKeycodeValue', () => {
  it('rejects 0xFF01 to 0xFFFF, which the macro format reads as another keycode', () => {
    expect(isMacroKeycodeValue(0xff00, 6)).toBe(true)
    expect(isMacroKeycodeValue(0xff01, 6)).toBe(false)
    expect(isMacroKeycodeValue(0xff05, 6)).toBe(false)
    expect(isMacroKeycodeValue(0xffff, 6)).toBe(false)
  })

  it('accepts one-byte keycodes only below the advanced macro protocol', () => {
    expect(isMacroKeycodeValue(0xff, 1)).toBe(true)
    expect(isMacroKeycodeValue(0x100, 1)).toBe(false)
    expect(isMacroKeycodeValue(0x100, 2)).toBe(true)
  })

  // A macro stores 16 bits, so a stand-in would be written as another key.
  it.each([1, 2, 5, 6])('rejects a v5 stand-in on protocol %d', (protocol) => {
    expect(isMacroKeycodeValue(0x999d1, protocol)).toBe(false)
  })

  it('rejects what is not a keycode value at all', () => {
    for (const v of [-1, 0x10000, 1.5, NaN, '4']) {
      expect(isMacroKeycodeValue(v, 6)).toBe(false)
    }
  })
})
