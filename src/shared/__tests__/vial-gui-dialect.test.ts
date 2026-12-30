// SPDX-License-Identifier: GPL-2.0-or-later

import { describe, it, expect, beforeEach, afterEach } from 'vitest'
import { deserialize, getProtocol, recreateKeycodes, setProtocol } from '../keycodes/keycodes'
import { vialGuiKeycode, vialGuiMacro } from '../vial-gui-dialect'
import { vilToVialGuiJson, vialGuiToVil } from '../vil-compat'
import type { VilFile } from '../types/protocol'

const LM1_LSFT = 0x5022
const LCSG_A = 0x0b04
const RCA_T_A = 0x3504
const KC_LANG3 = 0x92

const VIL: VilFile = {
  uid: '0x1',
  keymap: { '0,0,0': LM1_LSFT, '0,0,1': LCSG_A, '0,0,2': 0x0204, '0,0,3': 0x0100 | KC_LANG3 },
  encoderLayout: { '0,0,0': RCA_T_A, '0,0,1': 0x04 },
  macros: [],
  layoutOptions: 0,
  tapDance: [{ onTap: LCSG_A, onHold: 0x04, onDoubleTap: KC_LANG3, onTapHold: 0, tappingTerm: 200 }],
  combo: [{ key1: 0x04, key2: 0x05, key3: 0, key4: 0, output: LM1_LSFT }],
  keyOverride: [{ triggerKey: LCSG_A, replacementKey: 0x04, layers: 1, triggerMods: 0, negativeMods: 0, suppressedMods: 0, options: 0, enabled: true }],
  altRepeatKey: [{ lastKey: 0x04, altKey: LCSG_A, allowedMods: 0, options: 0, enabled: true }],
  qmkSettings: {},
}

const MACROS = [[['tap', 'KC_A', 'LCSG(KC_A)'], ['text', 'LCSG(KC_A)'], ['down', 'QK_LEADER'], ['delay', 5]]]

function exported(): { json: string; data: Record<string, unknown> } {
  const json = vilToVialGuiJson(VIL, { rows: 1, cols: 4, layers: 1, encoderCount: 1, vialProtocol: 6, viaProtocol: 9, macroActions: MACROS })
  return { json, data: JSON.parse(json) as Record<string, unknown> }
}

describe('keycodes in the files Pipette writes for vial-gui', () => {
  const previous = getProtocol()
  beforeEach(() => { setProtocol(6); recreateKeycodes() })
  afterEach(() => { setProtocol(previous); recreateKeycodes() })

  it('writes those that vial-gui has no name for in hex, and the others by name', () => {
    expect(exported().data).toMatchObject({
      layout: [[['0x5022', '0xb04', 'LSFT(KC_A)', '0x192']]],
      encoder_layout: [[['0x3504', 'KC_A']]],
      macro: [[['tap', 'KC_A', '0xb04'], ['text', 'LCSG(KC_A)'], ['down', '0x7c58'], ['delay', 5]]],
      tap_dance: [['0xb04', 'KC_A', '0x92', 'KC_NO', 200]],
      combo: [['KC_A', 'KC_B', 'KC_NO', 'KC_NO', '0x5022']],
      key_override: [{ trigger: '0xb04', replacement: 'KC_A' }],
      alt_repeat_key: [{ keycode: 'KC_A', alt_keycode: '0xb04' }],
    })
  })

  it('reads its own file back as the same keys', () => {
    const { json, data } = exported()
    const { keymap, encoderLayout, tapDance, combo, keyOverride, altRepeatKey } = vialGuiToVil(data, json, [])
    expect({ keymap, encoderLayout, tapDance, combo, keyOverride, altRepeatKey }).toEqual({
      keymap: VIL.keymap, encoderLayout: VIL.encoderLayout, tapDance: VIL.tapDance,
      combo: VIL.combo, keyOverride: VIL.keyOverride, altRepeatKey: VIL.altRepeatKey,
    })
  })

  it('keeps the name of a key that the protocol has no number for', () => {
    setProtocol(5)
    recreateKeycodes()
    // keycodes-v5.ts gives it a stand-in above 16 bits, on which vial-gui stops loading.
    const leader = deserialize('QK_LEADER')
    expect(leader).toBeGreaterThan(0xffff)
    expect(vialGuiKeycode(leader)).toBe('QK_LEADER')
    expect(vialGuiMacro([['tap', 'QK_LEADER']])).toEqual([['tap', 'QK_LEADER']])
  })

  it.each([-1, 9])('keeps the names in a file whose protocol %i does not say how its keycodes are numbered', (protocol) => {
    setProtocol(protocol)
    recreateKeycodes()
    expect(vialGuiKeycode(deserialize('LCSG_T(KC_A)'))).toBe('LCSG_T(KC_A)')
    expect(vialGuiMacro([['tap', 'LCSG_T(KC_A)']])).toEqual([['tap', 'LCSG_T(KC_A)']])
  })
})
