// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from 'vitest'
import type { KeyboardState } from '../../hooks/keyboard-types'
import { serializeAllMacros } from '../../../shared/macro'
import type { McpApprovalOutcome, McpApprovalRequest } from '../approval-store'
import { CANCELLED, REJECTED, STALE } from '../run-approved-write'
import { EXPORT_ABANDONED } from '../tools/files'
import { LIGHTING_SAVED_EVENT } from '../../components/editors/use-lighting-saved-snapshot'
import { setAltRepeatKey, setCombo, setKeyOverride, setTapDance } from '../tools/entries-write'
import { setMacro } from '../tools/macro-write'
import { setQmkSetting } from '../tools/qmk-settings-write'
import { setLighting } from '../tools/lighting-write'
import { setEncoder, setLayoutOptions } from '../tools/layout-write'
import { exportKeymap, savePracticeText } from '../tools/files'
import { MCP_TOOLS } from '../mcp-tool-registry'
import type { McpKeyboard, McpKeyboardActions, McpToolContext } from '../tools/context'
import { installApi, key, keyboardState, NOW, UID, type ApiMock } from './mcp-tools-fixtures'

const MACROS = [[{ type: 'text' as const, text: 'Hi' }], []]

/** The fixture keyboard with entries, macros, QMK settings, VialRGB, an
 *  encoder and a layout option ("Split Space": key (1,1) or keys (1,0)+(1,1)
 *  of block 0). */
function deviceState(): KeyboardState {
  const base = keyboardState()
  return {
    ...base,
    definition: { ...base.definition!, lighting: 'vialrgb', layouts: { keymap: [], labels: ['Split Space'] } },
    layout: {
      keys: [
        key(0, 0), key(0, 1),
        key(1, 0, { layoutIndex: 0, layoutOption: 1 }),
        key(1, 1, { layoutIndex: 0, layoutOption: 1 }),
        key(1, 1, { layoutIndex: 0, layoutOption: 0, width: 2 }),
      ],
    },
    dynamicCounts: { tapDance: 1, combo: 2, keyOverride: 1, altRepeatKey: 1, featureFlags: 0 },
    comboEntries: [{ key1: 0x04, key2: 0x05, key3: 0, key4: 0, output: 0x06 }, { key1: 0, key2: 0, key3: 0, key4: 0, output: 0 }],
    tapDanceEntries: [{ onTap: 0x04, onHold: 0xe0, onDoubleTap: 0, onTapHold: 0, tappingTerm: 200 }],
    keyOverrideEntries: [{ triggerKey: 0x2a, replacementKey: 0x4c, layers: 0xffff, triggerMods: 2, negativeMods: 0, suppressedMods: 2, options: 7, enabled: true }],
    altRepeatKeyEntries: [{ lastKey: 0x04, altKey: 0x05, allowedMods: 0, options: 0, enabled: false }],
    macroCount: 2,
    macroBufferSize: 16,
    macroBuffer: serializeAllMacros(MACROS, 6),
    parsedMacros: MACROS,
    supportedQsids: new Set([7, 8]),
    qmkSettingsValues: { 7: [200, 0], 8: [1] },
    encoderCount: 1,
    encoderLayout: new Map([['0,0,0', 0x80], ['0,0,1', 0x81]]),
    layoutOptions: 0,
    vialRGBVersion: 1,
    vialRGBSupported: [0, 1, 2],
    vialRGBMaxBrightness: 200,
    vialRGBMode: 1,
    vialRGBSpeed: 10,
    vialRGBHue: 20,
    vialRGBSat: 30,
    vialRGBVal: 40,
  }
}

type Actions = { [K in keyof McpKeyboardActions]: Mock<McpKeyboardActions[K]> }

interface Harness {
  context: McpToolContext
  actions: Actions
  approve: Mock<(request: McpApprovalRequest, signal: AbortSignal) => Promise<McpApprovalOutcome>>
  clearKeymapHistory: Mock<() => void>
  order: string[]
  state: () => KeyboardState
  setState: (state: KeyboardState) => void
}

function harness(initial: KeyboardState = deviceState(), outcome: McpApprovalOutcome = 'approved'): Harness {
  let current = initial
  const order: string[] = []
  const update = (patch: Partial<KeyboardState>) => {
    order.push('write')
    current = { ...current, ...patch }
  }
  const list = <T>(items: readonly T[], index: number, item: T) => items.map((e, i) => (i === index ? item : e))
  const fake: Partial<McpKeyboardActions> = {
    serialize: vi.fn(() => ({ version: 2, uid: UID, keymap: {} }) as unknown as ReturnType<McpKeyboardActions['serialize']>),
    serializeVialGui: vi.fn(() => '{"vil":true}'),
    setComboEntry: vi.fn(async (i, e) => update({ comboEntries: list(current.comboEntries, i, e) })),
    setTapDanceEntry: vi.fn(async (i, e) => update({ tapDanceEntries: list(current.tapDanceEntries, i, e) })),
    setKeyOverrideEntry: vi.fn(async (i, e) => update({ keyOverrideEntries: list(current.keyOverrideEntries, i, e) })),
    setAltRepeatKeyEntry: vi.fn(async (i, e) => update({ altRepeatKeyEntries: list(current.altRepeatKeyEntries, i, e) })),
    setMacroBuffer: vi.fn(async (buffer, parsedMacros) => update({ macroBuffer: buffer, parsedMacros: parsedMacros ?? null })),
    updateQmkSettingsValue: vi.fn((qsid, data) => update({ qmkSettingsValues: { ...current.qmkSettingsValues, [qsid]: data } })),
    setEncoder: vi.fn(async (layer, idx, dir, code) => update({ encoderLayout: new Map(current.encoderLayout).set(`${layer},${idx},${dir}`, code) })),
    setLayoutOptions: vi.fn(async (options) => update({ layoutOptions: options })),
    setBacklightBrightness: vi.fn(async (v) => update({ backlightBrightness: v })),
    setBacklightEffect: vi.fn(async (v) => update({ backlightEffect: v })),
    setRgblightBrightness: vi.fn(async (v) => update({ rgblightBrightness: v })),
    setRgblightEffect: vi.fn(async (v) => update({ rgblightEffect: v })),
    setRgblightEffectSpeed: vi.fn(async (v) => update({ rgblightEffectSpeed: v })),
    setRgblightColor: vi.fn(async (h, s) => update({ rgblightHue: h, rgblightSat: s })),
    setVialRGB: vi.fn(async (mode, speed, h, s, v) => update({ vialRGBMode: mode, vialRGBSpeed: speed, vialRGBHue: h, vialRGBSat: s, vialRGBVal: v })),
    requestUnlock: vi.fn(() => order.push('unlock')),
    waitForUnlock: vi.fn(async () => {}),
    pendingMacroWrites: vi.fn(() => null),
    rejectPendingUnlock: vi.fn(),
  }
  const actions = fake as unknown as Actions
  const approve = vi.fn(async (_request: McpApprovalRequest, _signal: AbortSignal): Promise<McpApprovalOutcome> => {
    order.push('approve')
    return outcome
  })
  const clearKeymapHistory = vi.fn(() => { order.push('clearHistory') })
  const context: McpToolContext = {
    keyboard: (): McpKeyboard => ({ state: current, deviceName: 'Test Board USB' }),
    now: () => NOW,
    writer: { actions: () => actions, approve, endApproval: vi.fn(), clearKeymapHistory },
  }
  return { context, actions, approve, clearKeymapHistory, order, state: () => current, setState: (state) => { current = state } }
}

let api: ApiMock

beforeEach(() => {
  installApi()
  api = window.vialAPI as unknown as ApiMock
  api.mcpBackupSave.mockResolvedValue({ success: true, entry: { id: '100', label: 'MCP', savedAt: NOW } })
})

afterEach(() => {
  vi.restoreAllMocks()
})

const unlocked = (state: KeyboardState): KeyboardState => ({ ...state, unlockStatus: { unlocked: true, inProgress: false, keys: [] } })
const firstRequest = (h: Harness) => h.approve.mock.calls[0][0]

describe('set_combo', () => {
  it('shows the entry before and after, backs up and writes', async () => {
    const h = harness()
    const result = await setCombo({ index: 1, keys: ['KC_J', 'KC_K'], output: 'KC_ESC' }, h.context)
    expect(firstRequest(h)).toEqual({
      tool: 'set_combo',
      backup: true,
      sections: [{ title: 'combo', changes: [{ label: '1', before: '{"keys":[],"output":"KC_NO"}', after: '{"keys":["KC_J","KC_K"],"output":"KC_ESCAPE"}' }] }],
    })
    expect(result).toMatchObject({ changed: true, backupId: '100', index: 1 })
    expect(h.state().comboEntries[1]).toEqual({ key1: 0x0d, key2: 0x0e, key3: 0, key4: 0, output: 0x29 })
    expect(h.actions.requestUnlock).not.toHaveBeenCalled()
  })

  it('returns changed: false without asking for the same entry', async () => {
    const h = harness()
    expect(await setCombo({ index: 0, keys: ['KC_A', 'KC_B'], output: 'KC_C' }, h.context)).toEqual({ changed: false })
    expect(h.approve).not.toHaveBeenCalled()
  })

  it('refuses an index past the entry count, too many keys and an unknown id', async () => {
    const h = harness()
    await expect(setCombo({ index: 2, keys: [], output: 'KC_NO' }, h.context)).rejects.toThrow('index must be an integer from 0 to 1')
    await expect(setCombo({ index: 0, keys: ['KC_A', 'KC_B', 'KC_C', 'KC_D', 'KC_E'], output: 'KC_NO' }, h.context)).rejects.toThrow('at most 4')
    await expect(setCombo({ index: 0, keys: ['KC_NOPE'], output: 'KC_NO' }, h.context)).rejects.toThrow('keys[0]: KC_NOPE')
    await expect(setCombo({ index: 0, keys: ['KC_A', 'KC_NO'], output: 'KC_B' }, h.context)).rejects.toThrow('cannot hold KC_NO')
    expect(h.approve).not.toHaveBeenCalled()
  })

  it('asks for the unlock when the output is QK_BOOT on a locked keyboard', async () => {
    const h = harness()
    await setCombo({ index: 1, keys: ['KC_Q', 'KC_W'], output: 'QK_BOOT' }, h.context)
    expect(h.order).toEqual(['approve', 'unlock', 'write'])
  })

  it('writes nothing when rejected', async () => {
    const h = harness(deviceState(), 'rejected')
    await expect(setCombo({ index: 1, keys: ['KC_J'], output: 'KC_K' }, h.context)).rejects.toThrow(REJECTED)
    expect(h.actions.setComboEntry).not.toHaveBeenCalled()
  })
})

describe('the other entries', () => {
  it('set_tap_dance checks the tapping term and writes the entry', async () => {
    const h = harness()
    const args = { index: 0, on_tap: 'KC_A', on_hold: 'KC_LCTL', on_double_tap: 'KC_B', on_tap_hold: 'KC_NO', tapping_term: 180 }
    await expect(setTapDance({ ...args, tapping_term: 10001 }, h.context)).rejects.toThrow('tapping_term must be an integer from 0 to 10000')
    await setTapDance(args, h.context)
    expect(h.state().tapDanceEntries[0]).toEqual({ onTap: 0x04, onHold: 0xe0, onDoubleTap: 0x05, onTapHold: 0, tappingTerm: 180 })
    expect(firstRequest(h).sections?.[0].title).toBe('tapDance')
  })

  it('set_key_override takes every field the editor has and keeps the option bits in range', async () => {
    const h = harness()
    const args = {
      index: 0, trigger_key: 'KC_BSPC', replacement_key: 'KC_DEL', layers: 1,
      trigger_mods: 2, negative_mods: 0, suppressed_mods: 2, options: 7, enabled: false,
    }
    await expect(setKeyOverride({ ...args, options: 64 }, h.context)).rejects.toThrow('options must be an integer from 0 to 63')
    await expect(setKeyOverride({ ...args, enabled: 1 }, h.context)).rejects.toThrow('enabled must be true or false')
    await setKeyOverride(args, h.context)
    expect(h.state().keyOverrideEntries[0]).toMatchObject({ layers: 1, enabled: false })
  })

  it('set_alt_repeat_key writes the entry', async () => {
    const h = harness()
    await setAltRepeatKey({ index: 0, last_key: 'KC_A', alt_key: 'KC_C', allowed_mods: 1, options: 2, enabled: true }, h.context)
    expect(h.state().altRepeatKeyEntries[0]).toEqual({ lastKey: 0x04, altKey: 0x06, allowedMods: 1, options: 2, enabled: true })
  })
})

describe('set_macro', () => {
  describe('on a macro that holds data that cannot be shown', () => {
    // Macro 0 is `a` and a control sequence, macro 1 only the sequence.
    const locked = () => harness({ ...deviceState(), macroBuffer: [0x61, 1, 8, 0, 1, 8, 0], parsedMacros: null })

    it.each([0, 1])('refuses new actions for macro %d, naming Clear', async (index) => {
      const h = locked()
      await expect(setMacro({ index, actions: [['text', 'x']] }, h.context)).rejects.toThrow(/Clear in the macro editor/)
      expect(h.approve).not.toHaveBeenCalled()
      expect(h.actions.setMacroBuffer).not.toHaveBeenCalled()
    })

    it.each([
      [0, [0, 1, 8, 0]],
      [1, [0x61, 1, 8, 0, 0]],
    ])('clears macro %d with an empty list', async (index, buffer) => {
      const h = locked()
      await setMacro({ index, actions: [] }, h.context)
      expect(h.approve).toHaveBeenCalled()
      expect(h.state().macroBuffer).toEqual(buffer)
    })
  })

  it('writes the macros it was not given back byte for byte', async () => {
    // A line feed, which the firmware types, and a control sequence that no
    // action stands for.
    const h = harness({ ...deviceState(), macroBuffer: [0x61, 0x0a, 1, 8, 0, 0], parsedMacros: null })
    await setMacro({ index: 1, actions: [['text', 'x']] }, h.context)
    expect(h.state().macroBuffer).toEqual([0x61, 0x0a, 1, 8, 0, 0x78, 0])
  })

  it('shows the old and new macro and always unlocks a locked keyboard', async () => {
    const h = harness()
    const result = await setMacro({ index: 1, actions: [['tap', 'KC_A', 'KC_B'], ['delay', 100], ['text', 'ok']] }, h.context)
    expect(firstRequest(h).sections).toEqual([{
      title: 'macros',
      changes: [{ label: '1', before: '[]', after: '[["tap","KC_A","KC_B"],["delay",100],["text","ok"]]' }],
    }])
    expect(h.order).toEqual(['approve', 'unlock', 'write'])
    expect(result).toMatchObject({ changed: true, index: 1 })
    expect(h.state().parsedMacros?.[1]).toEqual([{ type: 'tap', keycodes: [4, 5] }, { type: 'delay', delay: 100 }, { type: 'text', text: 'ok' }])
    expect(h.state().parsedMacros?.[0]).toEqual(MACROS[0])
  })

  it('does not ask for the unlock when the keyboard is unlocked', async () => {
    const h = harness(unlocked(deviceState()))
    await setMacro({ index: 1, actions: [['text', 'x']] }, h.context)
    expect(h.actions.requestUnlock).not.toHaveBeenCalled()
  })

  it('refuses macros over the buffer size, bad text and long delays', async () => {
    const h = harness()
    await expect(setMacro({ index: 1, actions: [['text', 'x'.repeat(20)]] }, h.context)).rejects.toThrow('this keyboard has 16')
    await expect(setMacro({ index: 1, actions: [['text', 'é']] }, h.context)).rejects.toThrow('printable ASCII')
    await expect(setMacro({ index: 1, actions: [['delay', 64001]] }, h.context)).rejects.toThrow('0 to 64000')
    await expect(setMacro({ index: 1, actions: [['tap', 'KC_A', 'KC_NO']] }, h.context)).rejects.toThrow('KC_NO cannot be part of a macro')
    await expect(setMacro({ index: 2, actions: [] }, h.context)).rejects.toThrow('index must be an integer from 0 to 1')
    await expect(setMacro({ index: 1, actions: [['tap', '0xff05']] }, h.context)).rejects.toThrow('a macro cannot hold this keycode')
    expect(h.actions.setMacroBuffer).not.toHaveBeenCalled()
    expect(h.approve).not.toHaveBeenCalled()
  })

  it('returns changed: false for the same macro', async () => {
    const h = harness()
    expect(await setMacro({ index: 0, actions: [['text', 'Hi']] }, h.context)).toEqual({ changed: false })
  })
})

describe('set_qmk_setting', () => {
  it('shows the tapping term caution and writes the bytes the keyboard holds', async () => {
    const h = harness()
    await setQmkSetting({ name: 'Tapping Term', value: 180 }, h.context)
    expect(firstRequest(h)).toMatchObject({
      caution: 'tappingTerm',
      sections: [{ title: 'qmkSettings', changes: [{ label: 'Tap-Hold/Tapping Term', before: '200', after: '180' }] }],
    })
    expect(api.qmkSettingsSet).toHaveBeenCalledWith(7, [180, 0])
    expect(h.state().qmkSettingsValues[7]).toEqual([180, 0])
  })

  it('sets one flag of a shared qsid without the caution', async () => {
    const h = harness()
    await setQmkSetting({ qsid: 8, bit: 1, value: true }, h.context)
    expect(firstRequest(h).caution).toBeUndefined()
    expect(api.qmkSettingsSet).toHaveBeenCalledWith(8, [3])
  })

  it('refuses ambiguous names, unsupported settings and values out of range', async () => {
    const h = harness()
    await expect(setQmkSetting({ qsid: 8, value: true }, h.context)).rejects.toThrow('more than one setting matches')
    await expect(setQmkSetting({ name: 'Combo/Time out period', value: 1 }, h.context)).rejects.toThrow('no such QMK setting')
    await expect(setQmkSetting({ qsid: 7, value: 10001 }, h.context)).rejects.toThrow('from 0 to 10000')
    await expect(setQmkSetting({ qsid: 7, value: true }, h.context)).rejects.toThrow('integer')
    expect(h.approve).not.toHaveBeenCalled()
  })

  it('returns changed: false for the current value', async () => {
    const h = harness()
    expect(await setQmkSetting({ qsid: 8, bit: 0, value: true }, h.context)).toEqual({ changed: false })
  })
})

describe('set_lighting', () => {
  it('writes the VialRGB values in one write, saves them and tells an open lighting editor', async () => {
    const h = harness()
    const saved = vi.fn()
    window.addEventListener(LIGHTING_SAVED_EVENT, saved)
    const result = await setLighting({ vialrgb: { mode: 2, brightness: 100 } }, h.context)
    expect(firstRequest(h)).toEqual({
      tool: 'set_lighting',
      backup: false,
      sections: [{ title: 'lighting', changes: [
        { label: 'vialrgb.mode', before: '1', after: '2' },
        { label: 'vialrgb.brightness', before: '40', after: '100' },
      ] }],
    })
    expect(h.actions.setVialRGB).toHaveBeenCalledTimes(1)
    expect(h.actions.setVialRGB).toHaveBeenCalledWith(2, 10, 20, 30, 100)
    expect(api.saveLighting).toHaveBeenCalledTimes(1)
    window.removeEventListener(LIGHTING_SAVED_EVENT, saved)
    expect(saved).toHaveBeenCalledTimes(1)
    expect((saved.mock.calls[0][0] as CustomEvent).detail).toMatchObject({ vialRGBMode: 2, vialRGBVal: 100, vialRGBHue: 20 })
    expect(result).toMatchObject({ previous: { 'vialrgb.mode': 1, 'vialrgb.brightness': 40 } })
  })

  it('refuses when a value it did not set changed while it waited', async () => {
    const h = harness()
    h.approve.mockImplementation(async () => {
      h.setState({ ...h.state(), vialRGBHue: 99 })
      return 'approved'
    })
    await expect(setLighting({ vialrgb: { brightness: 100 } }, h.context)).rejects.toThrow(STALE)
    expect(h.actions.setVialRGB).not.toHaveBeenCalled()
  })

  it('refuses groups the keyboard does not have, unsupported modes and brightness over the maximum', async () => {
    const h = harness()
    await expect(setLighting({ backlight: { brightness: 1 } }, h.context)).rejects.toThrow('no backlight')
    await expect(setLighting({ vialrgb: { mode: 9 } }, h.context)).rejects.toThrow("not one of this keyboard's modes")
    await expect(setLighting({ vialrgb: { brightness: 201 } }, h.context)).rejects.toThrow('from 0 to 200')
    await expect(setLighting({}, h.context)).rejects.toThrow('at least one')
  })

  it('returns changed: false for the current values', async () => {
    const h = harness()
    expect(await setLighting({ vialrgb: { speed: 10 } }, h.context)).toEqual({ changed: false })
    expect(api.saveLighting).not.toHaveBeenCalled()
  })
})

describe('set_encoder and set_layout_options', () => {
  it('set_encoder writes one direction and unlocks for QK_BOOT', async () => {
    const h = harness()
    await setEncoder({ layer: 0, index: 0, direction: 'ccw', keycode: 'QK_BOOT' }, h.context)
    expect(firstRequest(h).sections?.[0]).toEqual({ title: 'encoders', changes: [{ label: '0,0,ccw', before: 'KC__VOLDOWN', after: 'QK_BOOT' }] })
    expect(h.order).toEqual(['approve', 'unlock', 'write', 'clearHistory'])
    expect(h.state().encoderLayout.get('0,0,1')).toBe(0x7c00)
    await expect(setEncoder({ layer: 0, index: 1, direction: 'cw', keycode: 'KC_A' }, h.context)).rejects.toThrow('index must be an integer from 0 to 0')
    await expect(setEncoder({ layer: 0, index: 0, direction: 'up', keycode: 'KC_A' }, h.context)).rejects.toThrow('cw or ccw')
    await expect(setEncoder({ layer: 0, index: 0, direction: 'toString', keycode: 'KC_A' }, h.context)).rejects.toThrow('cw or ccw')
  })

  it('set_encoder and set_layout_options compare later reads with the state the request showed', async () => {
    for (const run of [
      (h: Harness) => setEncoder({ layer: 0, index: 0, direction: 'cw', keycode: 'KC_A' }, h.context),
      (h: Harness) => setLayoutOptions({ option: 0, value: true }, h.context),
    ]) {
      const h = harness()
      // Another write lands between the request and its approval.
      h.approve.mockImplementation(async () => {
        h.setState({ ...h.state(), encoderLayout: new Map(h.state().encoderLayout).set('0,0,0', 0x05), layoutOptions: 1 })
        return 'approved'
      })
      await expect(run(h)).rejects.toThrow(STALE)
      expect(h.clearKeymapHistory).not.toHaveBeenCalled()
    }
  })

  it('set_encoder refuses without asking when the value changed before its turn', async () => {
    const h = harness()
    const pending = setEncoder({ layer: 0, index: 0, direction: 'cw', keycode: 'KC_A' }, h.context)
    h.setState({ ...h.state(), encoderLayout: new Map(h.state().encoderLayout).set('0,0,0', 0x05) })
    await expect(pending).rejects.toThrow(STALE)
    expect(h.approve).not.toHaveBeenCalled()
    expect(h.actions.setEncoder).not.toHaveBeenCalled()
  })

  it('set_encoder clears the keymap history when the write throws', async () => {
    const h = harness()
    h.actions.setEncoder.mockRejectedValue(new Error('device gone'))
    await expect(setEncoder({ layer: 0, index: 0, direction: 'cw', keycode: 'KC_A' }, h.context)).rejects.toThrow('device gone')
    expect(h.clearKeymapHistory).toHaveBeenCalledTimes(1)
  })

  it('set_layout_options lists the keys that appear and go away', async () => {
    const h = harness()
    await setLayoutOptions({ option: 'split space', value: true }, h.context)
    expect(firstRequest(h).sections).toEqual([
      { title: 'layoutOptions', changes: [{ label: 'Split Space', before: 'false', after: 'true' }] },
      { title: 'layoutKeys', changes: [{ label: '1,0', before: '', after: 'KC_C' }] },
    ])
    expect(h.state().layoutOptions).toBe(1)
    await expect(setLayoutOptions({ option: 3, value: true }, h.context)).rejects.toThrow('get_layout_options')
    await expect(setLayoutOptions({ option: 0, value: 1 }, h.context)).rejects.toThrow('true or false')
  })

  it('set_layout_options refuses without asking when a listed key changed before its turn', async () => {
    const h = harness()
    const pending = setLayoutOptions({ option: 0, value: true }, h.context)
    // Key (1,0) appears with the option on; its layer 0 keycode is in the request.
    h.setState({ ...h.state(), keymap: new Map(h.state().keymap).set('0,1,0', 0x1d) })
    await expect(pending).rejects.toThrow(STALE)
    expect(h.approve).not.toHaveBeenCalled()
    expect(h.actions.setLayoutOptions).not.toHaveBeenCalled()
  })

  it('set_layout_options goes ahead when a key it does not list changed', async () => {
    const h = harness()
    const pending = setLayoutOptions({ option: 0, value: true }, h.context)
    h.setState({ ...h.state(), keymap: new Map(h.state().keymap).set('0,0,0', 0x1d).set('1,1,0', 0x1d) })
    await expect(pending).resolves.toMatchObject({ changed: true })
    expect(h.state().layoutOptions).toBe(1)
  })

  it('set_layout_options returns changed: false for the chosen value', async () => {
    const h = harness()
    expect(await setLayoutOptions({ option: 0, value: false }, h.context)).toEqual({ changed: false })
  })
})

describe('save_practice_text', () => {
  it('saves without approval and tells the open lists', async () => {
    api.typingTestTextStoreSave.mockResolvedValue({ success: true, data: { id: 't1', name: 'Drill', wordCount: 3 } })
    const changed = vi.fn()
    window.addEventListener('pipette:typing-test-texts-changed', changed)
    expect(await savePracticeText({ name: 'Drill', text: 'one two three' })).toEqual({ saved: true, id: 't1', name: 'Drill', wordCount: 3 })
    window.removeEventListener('pipette:typing-test-texts-changed', changed)
    expect(api.typingTestTextStoreSave).toHaveBeenCalledWith('Drill', 'one two three')
    expect(changed).toHaveBeenCalledTimes(1)
  })

  it('refuses a text over 5 MB before sending it, and explains the store errors', async () => {
    await expect(savePracticeText({ name: 'Big', text: 'a'.repeat(5 * 1024 * 1024 + 1) })).rejects.toThrow('larger than 5 MB')
    expect(api.typingTestTextStoreSave).not.toHaveBeenCalled()
    api.typingTestTextStoreSave.mockResolvedValue({ success: false, errorCode: 'DUPLICATE_NAME', error: 'x' })
    await expect(savePracticeText({ name: 'Drill', text: 'x' })).rejects.toThrow('already exists')
    await expect(savePracticeText({ name: '', text: 'x' })).rejects.toThrow('name must')
  })

  it('notes the word limit only when the text had more words', async () => {
    api.typingTestTextStoreSave.mockResolvedValue({ success: true, data: { id: 't2', name: 'Long', wordCount: 5000 } })
    expect(await savePracticeText({ name: 'Long', text: 'w '.repeat(6000) })).toMatchObject({ note: 'only the first 5000 words were kept' })
    expect(await savePracticeText({ name: 'Exact', text: 'w '.repeat(5000) })).not.toHaveProperty('note')
  })
})

describe('export_keymap', () => {
  it('opens the save dialog with the editor export and reports the path or a cancel', async () => {
    const h = harness()
    api.saveLayout.mockResolvedValue({ success: true, filePath: '/home/u/board.vil' })
    expect(await exportKeymap({ format: 'vil' }, h.context)).toEqual({ saved: true, format: 'vil', path: '/home/u/board.vil' })
    expect(api.saveLayout).toHaveBeenCalledWith('{"vil":true}', 'Test Board USB_current')
    api.exportKeymapC.mockResolvedValue({ success: false, error: 'cancelled' })
    expect(await exportKeymap({ format: 'c' }, h.context)).toEqual({ saved: false, format: 'c', reason: 'cancelled' })
    expect(api.exportKeymapC.mock.calls[0][0]).toContain('LAYOUT')
    expect(h.approve).not.toHaveBeenCalled()
    await expect(exportKeymap({ format: 'doc' }, h.context)).rejects.toThrow('vil, pdf or c')
  })

  it('brings the window up before it opens the save dialog', async () => {
    const h = harness()
    const order: string[] = []
    api.windowShow.mockImplementation(async () => {
      order.push('show')
      return true
    })
    api.saveLayout.mockImplementation(async () => {
      order.push('dialog')
      return { success: true, filePath: '/x.vil' }
    })
    await exportKeymap({ format: 'vil' }, h.context)
    expect(order).toEqual(['show', 'dialog'])
  })

  it('opens the save dialog also when the window cannot be shown', async () => {
    const h = harness()
    const error = vi.spyOn(console, 'error').mockImplementation(() => {})
    api.windowShow.mockRejectedValue(new Error('no window'))
    api.saveLayout.mockResolvedValue({ success: true, filePath: '/x.vil' })
    await expect(exportKeymap({ format: 'vil' }, h.context)).resolves.toMatchObject({ saved: true })
    expect(error).toHaveBeenCalled()
  })

  it('exports the keyboard as it is when its queued turn comes', async () => {
    const h = harness()
    api.exportKeymapC.mockResolvedValue({ success: true, filePath: '/x.c' })
    const pending = exportKeymap({ format: 'c' }, h.context)
    // A write queued ahead lands before the export's turn.
    h.setState({ ...h.state(), keymap: new Map(h.state().keymap).set('0,0,0', 0x1d) })
    await pending
    expect(api.exportKeymapC.mock.calls[0][0]).toContain('KC_Z')
  })

  it('does not open the dialog once cancelled, and does not report a dialog the client stopped waiting for', async () => {
    const h = harness()
    const cancelled = new AbortController()
    cancelled.abort()
    await expect(exportKeymap({ format: 'vil' }, { ...h.context, signal: cancelled.signal })).rejects.toThrow(CANCELLED)
    expect(api.saveLayout).not.toHaveBeenCalled()
    expect(api.windowShow).not.toHaveBeenCalled()
    const later = new AbortController()
    api.saveLayout.mockImplementation(async () => {
      later.abort()
      return { success: true, filePath: '/x.vil' }
    })
    await expect(exportKeymap({ format: 'vil' }, { ...h.context, signal: later.signal })).rejects.toThrow(EXPORT_ABANDONED)
  })
})

it('registers every write tool', () => {
  for (const name of ['set_combo', 'set_tap_dance', 'set_key_override', 'set_alt_repeat_key', 'set_macro', 'set_qmk_setting',
    'set_lighting', 'set_encoder', 'set_layout_options', 'save_practice_text', 'export_keymap']) {
    expect(MCP_TOOLS[name]).toBeTypeOf('function')
  }
})
