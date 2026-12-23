// SPDX-License-Identifier: GPL-2.0-or-later

import { describe, it, expect } from 'vitest'
import { withMacrosInPlace } from '../vil-macros'

const V1 = 1
const V2 = 6
const C = [['text', 'C']]

describe('withMacrosInPlace', () => {
  it.each([
    ['a KC_NO', V2, [1, 1, 4, 1, 1, 0, 0, 0x43, 0], [[['tap', 'KC_A', 'KC_NO']], C], [1, 1, 4, 0, 0x43, 0]],
    ['a KC_NO (v1)', V1, [1, 4, 1, 0, 0, 0x43, 0], [[['tap', 'KC_A', 'KC_NO']], C], [1, 4, 0, 0x43, 0]],
    ['a keycode cut to 0 (v1)', V1, [1, 0, 0, 0x43, 0], [[['tap', '0x5200']], C], [0, 0x43, 0]],
    ['an overflowed delay', V2, [1, 4, 1, 256, 0, 0x43, 0], [[['delay', 65025]], C], [1, 4, 255, 255, 0, 0x43, 0]],
  ])('rebuilds bytes that hold %s', (_, vialProtocol, macros, macroJson, expected) => {
    const vil = withMacrosInPlace({ vialProtocol, macros, macroJson }, V2)
    expect(vil).toEqual({ vialProtocol, macros: expected, macroJson: undefined })
  })

  it('uses the fallback protocol for a file without one', () => {
    const vil = { macros: [1, 4, 1, 0, 0, 0x43, 0], macroJson: [[['tap', 'KC_A', 'KC_NO']], C] }
    expect(withMacrosInPlace(vil, V1).macros).toEqual([1, 4, 0, 0x43, 0])
  })

  it.each([
    ['KC_NO stands for a key whose name was unknown', [1, 1, 4, 1, 5, 20, 119, 0, 0x43, 0], [[['tap', 'KC_A', 'KC_NO']], C]],
    ['KC_NO was left out of the bytes', [1, 1, 4, 0, 0x43, 0], [[['tap', 'KC_A', 'KC_NO']], C]],
    ['a name is unknown', [1, 1, 4, 1, 5, 20, 119, 0, 0x43, 0], [[['tap', 'KC_A', 'NOT_A_KEY']], C]],
    ['the bytes hold more macros', [0x41, 0, 0x42, 0], [[['text', 'A'], ['text', '']], []]],
    ['nothing is shifted', [1, 1, 4, 0, 0x43, 0], [[['tap', 'KC_A']], C]],
    ['a macro cannot be parsed', [1, 1, 0, 0, 0], [[['tap', 'KC_NO']], [['nope']]]],
    ['there is no macroJson', [1, 1, 0, 0], undefined],
    ['there are no bytes', [], [[['tap', 'KC_NO']]]],
  ])('returns the file as it is when %s', (_, macros, macroJson) => {
    const vil = { vialProtocol: V2, macros, macroJson }
    expect(withMacrosInPlace(vil, V2)).toBe(vil)
  })
})
