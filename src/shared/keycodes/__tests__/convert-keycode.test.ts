// SPDX-License-Identifier: GPL-2.0-or-later

import { describe, it, expect } from 'vitest'
import { convertKeycode } from '../convert-keycode'
import { deserialize, serialize } from '../keycodes'
import { keycodesV5 } from '../keycodes-v5'
import { keycodesV6 } from '../keycodes-v6'
import { withDeserializeProtocol, withSerializeProtocol } from '../with-protocol'

const NOT_A_KEY = /^(MOD_|QMK_|QK_TO$)|\(kc\)$/
/** Macros and layers that firmware does not have share their v5 numbers. */
const SHARED_V5 = /^(M(1[1-9]\d|2\d\d)|TO\((1[6-9]|2\d|3[01])\))$/

describe('convertKeycode', () => {
  it('gives every named v5 keycode the v6 number of its name', () => {
    const wrong = Object.keys(keycodesV5.kc)
      .filter((name) => !NOT_A_KEY.test(name) && !SHARED_V5.test(name))
      .filter((name) => convertKeycode(keycodesV5.kc[name], 5, 6) !== keycodesV6.kc[name])
    expect(wrong).toEqual([])
  })

  it('gives every v6 keycode that v5 has its v5 number, and the others KC_NO', () => {
    const lacking = /^(M(1[3-9]\d|12[89]|2\d\d)|TO\((1[6-9]|2\d|3[01])\))$/
    const wrong = Object.keys(keycodesV6.kc)
      .filter((name) => !NOT_A_KEY.test(name) && !name.startsWith('SH_'))
      .filter((name) => {
        const v5 = keycodesV5.kc[name]
        return convertKeycode(keycodesV6.kc[name], 6, 5) !== (v5 >= 0x9990 || lacking.test(name) ? 0 : v5)
      })
    expect(wrong).toEqual([])
  })

  it('agrees with reading the name of a v5 number under v6', () => {
    // Every number, but of a masked keycode only a few inner keys.
    const codes = Array.from({ length: 0x10000 }, (_, code) => code)
      .filter((code) => !keycodesV5.masked.has(code & 0xff00) || [0x00, 0x04, 0xf0].includes(code & 0xff))
    const names = withSerializeProtocol(5, () => codes.map((code) => serialize(code)))
    const wrong = withDeserializeProtocol(6, () => names.flatMap((name, i) => {
      if (name.startsWith('0x')) return [] // no name without a keyboard
      const byName = deserialize(name)
      return byName !== 0 && byName !== convertKeycode(codes[i], 5, 6) ? [name] : []
    }))
    expect(wrong).toEqual([])
  })

  it.each([
    ['DF(1)', 0x5201, 0x5241],
    ['LT1(KC_A)', 0x4104, 0x4104],
    ['LT1(KC_MS_U)', 0x41f0, 0x41cd],
    ['LCTL_T(KC_A)', 0x6104, 0x2104],
    ['LM2(MOD_LSFT)', 0x5922, 0x5042],
    ['TO(0)', 0x5010, 0x5200],
    ['M0', 0x5f12, 0x7700],
    ['USER00', 0x5f80, 0x7e00],
    ['QK_BOOT', 0x5c00, 0x7c00],
  ])('converts %s both ways', (_, v5, v6) => {
    expect(convertKeycode(v5, 5, 6)).toBe(v6)
    expect(convertKeycode(v6, 6, 5)).toBe(v5)
  })

  it('makes a v6 layer-mod key with a right-hand modifier KC_NO, which v5 cannot hold', () => {
    expect(convertKeycode(keycodesV6.kc.QK_LAYER_MOD | (1 << 5) | 0x11, 6, 5)).toBe(0)
  })

  it.each([
    ['QK_USER_0, RSAG_T in v5', 0x7e40, 6, 5],
    ['PB_1, RALT_T in v5', 0x7440, 6, 5],
    ['an unnamed basic number, a mouse button in v5', 0xf5, 6, 5],
    ['SH_T with a mouse key, SH_TOGG in v5', 0x56cd, 6, 5],
  ])('makes %s KC_NO', (_, code, from, to) => {
    expect(convertKeycode(code, from, to)).toBe(0)
  })

  it('converts the number a file holds for a swap-hands key in v5', () => {
    expect([0x999d1, 0x999d7].map((code) => convertKeycode(code, 5, 6))).toEqual([0x56f0, 0x56f6])
  })

  it.each([0x56f0, 0x56f6, 0x5604])('keeps the swap-hands key %d both ways', (code) => {
    expect(convertKeycode(code, 5, 6)).toBe(code)
    expect(convertKeycode(code, 6, 5)).toBe(code)
  })

  it.each([[5, 6, 0x5fff], [4, 5, 0x5201], [6, 6, 0x5241], [-1, 6, 0x5201], [9, 6, 0x5201], [5, -1, 0x5201]])(
    'keeps the number from protocol %d to %d of %d', (from, to, code) => {
      expect(convertKeycode(code, from, to)).toBe(code)
    })
})
