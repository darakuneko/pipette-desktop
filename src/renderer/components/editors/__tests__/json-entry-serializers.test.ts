// SPDX-License-Identifier: GPL-2.0-or-later

import { describe, it, expect, afterAll } from 'vitest'
import {
  altRepeatKeyToJson,
  comboToJson,
  isValidKeycode,
  keyOverrideToJson,
  macroToJson,
  parseAltRepeatKey,
  parseCombo,
  parseKeyOverride,
  parseMacro,
} from '../json-entry-serializers'
import type { MacroAction } from '../../../../shared/macro'
import { getProtocol, recreateKeycodes, setProtocol } from '../../../../shared/keycodes/keycodes'

const t = (key: string, opts?: Record<string, unknown>): string => `${key}:${JSON.stringify(opts ?? {})}`

describe('isValidKeycode', () => {
  it('accepts names and 16-bit hex values', () => {
    for (const kc of ['KC_NO', 'KC_A', '0x7e45', '0xffff']) {
      expect(isValidKeycode(kc)).toBe(true)
    }
  })

  it('rejects values outside 16 bits and unknown names', () => {
    for (const kc of ['0x12345', '-1', '0x17C00', 'KC_AAAA']) {
      expect(isValidKeycode(kc)).toBe(false)
    }
  })
})

describe('JSON editors with keycodes outside 16 bits', () => {
  it.each(['0x12345', '-1', '0x17C00'])('refuses %s with the unknown keycode error', (bad) => {
    const combo = JSON.stringify([['KC_A', 'KC_NO', 'KC_NO', 'KC_NO', bad]])
    expect(parseCombo(combo, 1, t).error).toBe(`editor.combo.unknownKeycode:{"keycode":"${bad}"}`)

    const override = JSON.stringify([{
      triggerKey: bad, replacementKey: 'KC_A', layers: 1, triggerMods: 0,
      negativeMods: 0, suppressedMods: 0, options: 0, enabled: true,
    }])
    expect(parseKeyOverride(override, 1, t).error).toBe(`editor.keyOverride.unknownKeycode:{"keycode":"${bad}"}`)

    const altRepeat = JSON.stringify([{ lastKey: 'KC_A', altKey: bad, allowedMods: 0, options: 0, enabled: true }])
    expect(parseAltRepeatKey(altRepeat, 1, t).error).toBe(`editor.altRepeatKey.unknownKeycode:{"keycode":"${bad}"}`)
  })
})

describe('JSON editors on a v5 keyboard', () => {
  const previous = getProtocol()
  afterAll(() => {
    setProtocol(previous)
    recreateKeycodes()
  })

  it('round-trips SH_TOGG on protocol 5', () => {
    setProtocol(5)
    recreateKeycodes()

    const combo = JSON.stringify([['SH_TOGG', 'KC_NO', 'KC_NO', 'KC_NO', 'SH_TOGG']])
    const parsedCombo = parseCombo(combo, 1, t)
    expect(parsedCombo.error).toBeNull()
    expect(parsedCombo.value![0].key1).toBe(0x56f0)
    expect(JSON.parse(comboToJson(parsedCombo.value!))).toEqual(JSON.parse(combo))

    const override = [{
      triggerKey: 'SH_TOGG', replacementKey: 'SH_TOGG', layers: 1, triggerMods: 0,
      negativeMods: 0, suppressedMods: 0, options: 0, enabled: true,
    }]
    const parsedOverride = parseKeyOverride(JSON.stringify(override), 1, t)
    expect(JSON.parse(keyOverrideToJson(parsedOverride.value!))).toEqual(override)

    const altRepeat = [{ lastKey: 'SH_TOGG', altKey: 'SH_TOGG', allowedMods: 0, options: 0, enabled: true }]
    const parsedAltRepeat = parseAltRepeatKey(JSON.stringify(altRepeat), 1, t)
    expect(JSON.parse(altRepeatKeyToJson(parsedAltRepeat.value!))).toEqual(altRepeat)
  })
})

describe('parseMacro', () => {
  it('refuses keycodes the macro format cannot hold', () => {
    const json = JSON.stringify([[['tap', '0xff05']]])
    expect(parseMacro(json, 1, t, 6).error).toBe('editor.macro.invalidMacroEntry:{"index":0}')
  })

  it('refuses two-byte keycodes below the advanced macro protocol', () => {
    const json = JSON.stringify([[['tap', '0x7e45']]])
    expect(parseMacro(json, 1, t, 1).error).toBe('editor.macro.invalidMacroEntry:{"index":0}')
    expect(parseMacro(json, 1, t, 6).value).toEqual([[{ type: 'tap', keycodes: [0x7e45] }]])
  })
})

describe('parseMacro with macros as they are held', () => {
  const held: MacroAction[][] = [[{ type: 'text', text: 'a\n' }], [{ type: 'text', text: 'b' }]]

  it('takes an unchanged macro that it would refuse as input', () => {
    const json = macroToJson([held[0], [{ type: 'text', text: 'c' }]])
    expect(parseMacro(json, 2, t, 6, held).value).toEqual([held[0], [{ type: 'text', text: 'c' }]])
  })

  it('refuses it once changed', () => {
    const json = macroToJson([[{ type: 'text', text: 'x\n' }], held[1]])
    expect(parseMacro(json, 2, t, 6, held).error).toBe('editor.macro.invalidMacroEntry:{"index":0}')
  })
})
