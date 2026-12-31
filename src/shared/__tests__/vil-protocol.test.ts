// SPDX-License-Identifier: GPL-2.0-or-later

import { describe, it, expect } from 'vitest'
import { withSerializeProtocol } from '../keycodes/with-protocol'
import type { VilFile } from '../types/protocol'
import { vilForKeyboard } from '../vil-protocol'

const V5_FILE: VilFile = {
  uid: '0x1',
  vialProtocol: 5,
  keymap: { '0,0,0': 0x5201, '0,0,1': 0x04, '0,0,2': 0x5fff },
  encoderLayout: { '0,0,0': 0xf9, '0,1,0': -1 },
  macros: [1, 5, 0x01, 0x52, 0, 0x43, 0],
  macroJson: [[['tap', 'DF(1)']], [['text', 'C']]],
  layoutOptions: 3,
  tapDance: [{ onTap: 0x5201, onHold: 0x6104, onDoubleTap: 0, onTapHold: 0, tappingTerm: 0x5201 }],
  combo: [{ key1: 0xf0, key2: 0x04, key3: 0, key4: 0, output: 0x5c00 }],
  keyOverride: [{ triggerKey: 0xf0, replacementKey: 0x5201, layers: 0x5201, triggerMods: 1, negativeMods: 0, suppressedMods: 0, options: 7, enabled: true }],
  altRepeatKey: [{ lastKey: 0xf0, altKey: 0x5201, allowedMods: 0, options: 0, enabled: true }],
  qmkSettings: { 7: [200, 0] },
}

describe('vilForKeyboard', () => {
  it('converts every keycode of the file, and nothing else', () => {
    const vil = withSerializeProtocol(6, () => vilForKeyboard(V5_FILE, 6))
    expect(vil).toEqual({
      ...V5_FILE,
      vialProtocol: 6,
      keymap: { '0,0,0': 0x5241, '0,0,1': 0x04, '0,0,2': 0x5fff },
      encoderLayout: { '0,0,0': 0xd9, '0,1,0': -1 },
      macros: [1, 5, 0x41, 0x52, 0, 0x43, 0],
      macroJson: [[['tap', expect.stringMatching(/^(DF\(1\)|0x5241)$/)]], [['text', 'C']]],
      tapDance: [{ onTap: 0x5241, onHold: 0x2104, onDoubleTap: 0, onTapHold: 0, tappingTerm: 0x5201 }],
      combo: [{ key1: 0xcd, key2: 0x04, key3: 0, key4: 0, output: 0x7c00 }],
      keyOverride: [{ ...V5_FILE.keyOverride[0], triggerKey: 0xcd, replacementKey: 0x5241 }],
      altRepeatKey: [{ ...V5_FILE.altRepeatKey[0], lastKey: 0xcd, altKey: 0x5241 }],
    })
  })

  it('keeps the bytes of a macro that the conversion does not change', () => {
    // A line feed, which the firmware types, and a control sequence that no
    // action stands for.
    const file: VilFile = {
      ...V5_FILE,
      macros: [0x61, 0x0a, 1, 8, 0, 1, 5, 0x01, 0x52, 0],
      macroJson: [[['text', 'a\n']], [['tap', 'DF(1)']]],
    }
    const vil = withSerializeProtocol(6, () => vilForKeyboard(file, 6))
    expect(vil.macros).toEqual([0x61, 0x0a, 1, 8, 0, 1, 5, 0x41, 0x52, 0])
  })

  it('does not convert twice', () => {
    withSerializeProtocol(6, () => {
      const once = vilForKeyboard(V5_FILE, 6)
      expect(vilForKeyboard(once, 6)).toEqual(once)
    })
  })

  it.each([[5, 4], [undefined, 6], [-1, 6], [9, 6], [5, -1]])('leaves the keymap of a file of protocol %s alone on %d', (from, to) => {
    expect(vilForKeyboard({ ...V5_FILE, vialProtocol: from }, to).keymap).toBe(V5_FILE.keymap)
  })

  it('keeps the zeros after the last macro', () => {
    const macros = [...V5_FILE.macros, 0, 0, 0]
    expect(vilForKeyboard({ ...V5_FILE, macros }, 6).macros).toEqual([1, 5, 0x41, 0x52, 0, 0x43, 0, 0, 0, 0])
  })

  it('converts the macros of a file without macroJson', () => {
    const vil = vilForKeyboard({ ...V5_FILE, macroJson: undefined }, 6)
    expect(vil.macros).toEqual([1, 5, 0x41, 0x52, 0, 0x43, 0])
    expect(vil.macroJson).toBeUndefined()
  })
})
