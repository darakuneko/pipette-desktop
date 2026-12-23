// SPDX-License-Identifier: GPL-2.0-or-later

import { describe, it, expect } from 'vitest'
import { deserialize } from '../keycodes/keycodes'
import { withDeserializeProtocol } from '../keycodes/with-protocol'
import { withStoredMacros } from '../vil-macros'

const V1 = 1
const V2 = 6
const C = [['text', 'C']]

describe('withStoredMacros', () => {
  it.each([
    ['a KC_NO', V2, [1, 1, 4, 1, 1, 0, 0, 0x43, 0], [[['tap', 'KC_A', 'KC_NO']], C], [1, 1, 4, 0, 0x43, 0], [[['tap', 'KC_A']], C]],
    ['a KC_NO (v1)', V1, [1, 4, 1, 0, 0, 0x43, 0], [[['tap', 'KC_A', 'KC_NO']], C], [1, 4, 0, 0x43, 0], [[['tap', 'KC_A']], C]],
    ['a keycode cut to 0 (v1)', V1, [1, 0, 0, 0x43, 0], [[['tap', '0x5200']], C], [0, 0x43, 0], [[], C]],
    ['an overflowed delay', V2, [1, 4, 1, 256, 0, 0x43, 0], [[['delay', 65025]], C], [1, 4, 255, 255, 0, 0x43, 0], [[['delay', 65024]], C]],
    ['a KC_NO after a name that needs a keyboard', V2, [1, 5, 1, 0x77, 1, 1, 0, 0, 0x43, 0], [[['tap', 'M1', 'KC_NO']], C], [1, 5, 1, 0x77, 0, 0x43, 0], [[['tap', '0x7701']], C]],
  ])('rebuilds shifted bytes that hold %s', (_, vialProtocol, macros, macroJson, expected, expectedJson) => {
    expect(withStoredMacros({ vialProtocol, macros, macroJson }, V2)).toEqual({ vialProtocol, macros: expected, macroJson: expectedJson })
  })

  it('uses the fallback protocol for a file without one', () => {
    const vil = { macros: [1, 4, 1, 0, 0, 0x43, 0], macroJson: [[['tap', 'KC_A', 'KC_NO']], C] }
    expect(withStoredMacros(vil, V1).macros).toEqual([1, 4, 0, 0x43, 0])
  })

  it.each([
    ['KC_NO stands for a key whose name was unknown', [1, 1, 4, 1, 5, 1, 0x77, 0, 0x43, 0], [[['tap', 'KC_A', 'KC_NO']], C], [[['tap', 'KC_A', '0x7701']], C]],
    ['a name needs a keyboard', [1, 5, 1, 0x77, 0, 0x43, 0], [[['tap', 'M1']], C], [[['tap', '0x7701']], C]],
    ['a name is unknown', [1, 1, 4, 1, 5, 1, 0x77, 0, 0x43, 0], [[['tap', 'KC_A', 'NOT_A_KEY']], C], [[['tap', 'KC_A', '0x7701']], C]],
    ['a macro cannot be parsed', [1, 1, 4, 0, 0x43, 0], [[['tap', 'KC_A']], [['nope']]], [[['tap', 'KC_A']], C]],
    ['the bytes end early', [0x43, 0], [[['tap', 'KC_A']], C], [C, []]],
  ])('makes macroJson anew from the bytes when %s', (_, macros, macroJson, expected) => {
    expect(withStoredMacros({ vialProtocol: V2, macros, macroJson }, V2)).toEqual({ vialProtocol: V2, macros, macroJson: expected })
  })

  it.each([
    ['both hold the same', V2, [1, 1, 4, 0, 0x43, 0], [[['tap', 'KC_A']], C]],
    ['the bytes go on after the last macro', V2, [1, 1, 4, 0, 0x43, 0, 0, 0x7a, 0], [[['tap', 'KC_A']], C]],
    ['KC_NO was left out of the bytes', V2, [1, 1, 4, 0, 0x43, 0], [[['tap', 'KC_A', 'KC_NO']], C]],
    ['there is no macroJson', V2, [1, 1, 0, 0], undefined],
    ['there are no bytes', V2, [], [[['tap', 'KC_NO']]]],
  ])('returns the file as it is when %s', (_, vialProtocol, macros, macroJson) => {
    const vil = { vialProtocol, macros, macroJson }
    expect(withStoredMacros(vil, V2)).toBe(vil)
  })

  it('keeps names whose codes differ between the protocol of the file and the current one', () => {
    const code = withDeserializeProtocol(5, () => deserialize('RGB_TOG'))
    expect(code).not.toBe(withDeserializeProtocol(V2, () => deserialize('RGB_TOG')))
    const vil = { vialProtocol: 5, macros: [1, 5, code & 0xff, code >> 8, 0], macroJson: [[['tap', 'RGB_TOG']]] }
    expect(withDeserializeProtocol(V2, () => withStoredMacros(vil, V2))).toBe(vil)
  })
})
