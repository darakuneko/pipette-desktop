// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { beforeEach, describe, expect, it } from 'vitest'
import {
  getDynamicEntries,
  getEncoders,
  getKeymap,
  getLayoutOptions,
  getLighting,
  getMacros,
  getQmkSettings,
  getStatus,
  listKeyboards,
} from '../tools/device'
import { NO_KEYBOARD, connectedKeyboard } from '../tools/context'
import { diffSnapshot, listSnapshots } from '../tools/snapshots'
import { installApi, key, keyboardState, testContext, testKeyboard, UID } from './mcp-tools-fixtures'

beforeEach(() => {
  installApi()
})

describe('connectedKeyboard', () => {
  it('needs a connected device and a loaded keyboard', () => {
    const keyboard = keyboardState()
    expect(connectedKeyboard({ keyboard, deviceName: null })).toBeNull()
    expect(connectedKeyboard({ keyboard: { ...keyboard, loading: true }, deviceName: 'x' })).toBeNull()
    expect(connectedKeyboard({ keyboard: { ...keyboard, isDummy: true }, deviceName: 'x' })).toBeNull()
    expect(connectedKeyboard({ keyboard, deviceName: 'x' })?.state.uid).toBe(UID)
  })
})

describe('device tools', () => {
  it('lists the keyboards with analytics by name and uid only', async () => {
    expect(await listKeyboards()).toEqual({ keyboards: [{ uid: UID, name: 'Test Board' }] })
  })

  it('reports the status, connected or not', () => {
    expect(getStatus({}, testContext(null))).toEqual({ connected: false })
    expect(getStatus({}, testContext())).toMatchObject({
      connected: true, name: 'Test Board', uid: UID, vialProtocol: 6, layers: 2, locked: true,
    })
  })

  it('refuses keyboard reads while nothing is connected', () => {
    for (const tool of [getKeymap, getDynamicEntries, getMacros, getQmkSettings, getLighting, getEncoders, getLayoutOptions]) {
      expect(() => tool({}, testContext(null))).toThrow(NO_KEYBOARD)
    }
  })

  it('returns the keymap per layer aligned with the keys', () => {
    const result = getKeymap({}, testContext()) as {
      keys: { row: number; col: number }[]
      layers: { layer: number; keycodes: string[] }[]
      layerNames: string[]
    }
    expect(result.keys.map((k) => [k.row, k.col])).toEqual([[0, 0], [0, 1], [1, 0], [1, 1]])
    expect(result.layers[0].keycodes.slice(0, 3)).toEqual(['KC_A', 'KC_B', 'KC_C'])
    expect(result.layers[1].keycodes[0]).toBe('KC_1')
    expect(result.layerNames).toEqual(['Base', 'Num'])
    const one = getKeymap({ layer: 1 }, testContext()) as { layers: unknown[] }
    expect(one.layers).toHaveLength(1)
    expect(() => getKeymap({ layer: 5 }, testContext())).toThrow('layer must be below 2')
  })

  it('leaves out keys of a layout option that is not chosen', () => {
    const state = keyboardState()
    state.definition = { ...state.definition!, layouts: { keymap: [], labels: ['Split'] } }
    state.layoutOptions = 0
    state.layout = { keys: [key(0, 0), key(0, 1, { layoutIndex: 0, layoutOption: 1 })] }
    const result = getKeymap({}, testContext(testKeyboard(state))) as { keys: unknown[] }
    expect(result.keys).toHaveLength(1)
    expect(getLayoutOptions({}, testContext(testKeyboard(state)))).toEqual({
      packed: 0, options: [{ index: 0, name: 'Split', kind: 'boolean', value: false }],
    })
  })

  it('serializes dynamic entries to QMK ids', () => {
    const state = keyboardState()
    state.comboEntries = [{ key1: 0x04, key2: 0x05, key3: 0, key4: 0, output: 0x29 }]
    state.tapDanceEntries = [{ onTap: 0x04, onHold: 0xe0, onDoubleTap: 0, onTapHold: 0, tappingTerm: 200 }]
    const result = getDynamicEntries({}, testContext(testKeyboard(state))) as {
      combo: { keys: string[]; output: string }[]
      tapDance: { onHold: string }[]
    }
    expect(result.combo[0]).toEqual({ index: 0, keys: ['KC_A', 'KC_B'], output: 'KC_ESCAPE' })
    expect(result.tapDance[0].onHold).toBe('KC_LCTRL')
  })

  it('returns the macros in their text form', () => {
    expect(getMacros({}, testContext())).toMatchObject({ macros: [{ index: 0, actions: [['text', 'Hi'], ['tap', 'KC_A']] }] })
  })

  it('decodes QMK settings little-endian and by bit', () => {
    const state = keyboardState()
    state.supportedQsids = new Set([7, 21])
    state.qmkSettingsValues = { 7: [0x2c, 0x01], 21: [0x02, 0, 0, 0] }
    const { settings } = getQmkSettings({}, testContext(testKeyboard(state))) as { settings: Record<string, unknown>[] }
    expect(settings.find((s) => s.qsid === 7)).toMatchObject({ value: 300 })
    const magic = settings.filter((s) => s.qsid === 21)
    expect(magic[0]).toMatchObject({ bit: 0, value: false })
    expect(magic[1]).toMatchObject({ bit: 1, value: true })
  })

  it('reports only the lighting the keyboard has', () => {
    expect(getLighting({}, testContext())).toEqual({ type: 'none' })
    const state = keyboardState()
    state.definition = { ...state.definition!, lighting: 'qmk_backlight' }
    state.backlightBrightness = 100
    expect(getLighting({}, testContext(testKeyboard(state)))).toEqual({ type: 'qmk_backlight', backlight: { brightness: 100, effect: 0 } })
  })

  it('lists the encoders per layer', () => {
    const state = keyboardState()
    state.encoderCount = 1
    state.encoderLayout = new Map([['0,0,0', 0x80], ['0,0,1', 0x81]])
    const result = getEncoders({}, testContext(testKeyboard(state))) as { layers: { encoders: unknown[] }[] }
    expect(result.layers[0].encoders[0]).toEqual({ index: 0, cw: 'KC__VOLUP', ccw: 'KC__VOLDOWN' })
    expect(getEncoders({}, testContext())).toEqual({ encoderCount: 0, layers: [] })
  })
})

describe('snapshot tools', () => {
  it('lists the snapshots that are not deleted', async () => {
    expect(await listSnapshots({}, testContext())).toEqual({
      uid: UID, snapshots: [{ id: 's1', label: 'Before', savedAt: '2026-06-01T00:00:00.000Z' }],
    })
  })

  it('needs a uid when nothing is connected', async () => {
    await expect(listSnapshots({}, testContext(null))).rejects.toThrow('uid is required')
  })

  it('diffs the current keymap against a snapshot', async () => {
    const result = await diffSnapshot({ id: 's1' }, testContext())
    expect(result).toMatchObject({
      differenceCount: 1,
      truncated: false,
      differences: [{ layer: 0, row: 0, col: 1, snapshot: 'KC_D', current: 'KC_B' }],
      layers: { snapshot: 1, current: 2 },
    })
    await expect(diffSnapshot({}, testContext())).rejects.toThrow('id is required')
  })
})
