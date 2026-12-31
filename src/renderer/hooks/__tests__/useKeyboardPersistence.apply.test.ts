// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom
//
// What `applyVilFile` writes and keeps when the file and the keyboard differ:
// a file without layer names, with fewer or larger macros, and with fewer or
// more keys, encoders, entries and QMK settings than the keyboard has.

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { renderHook, act } from '@testing-library/react'
import { useRef, useState } from 'react'
import { useKeyboardPersistence } from '../useKeyboardPersistence'
import { emptyState } from '../keyboard-types'
import type { ApplyVilResult, BootGuardRef, KeyboardState } from '../keyboard-types'
import { resolveTappingTermMs } from '../../../shared/qmk-settings-tapping-term'
import type { ComboEntry, VilFile } from '../../../shared/types/protocol'

const combo = (output: number): ComboEntry => ({ key1: 4, key2: 5, key3: 0, key4: 0, output })

const FILE: VilFile = {
  uid: '0x1',
  vialProtocol: 6,
  keymap: { '0,0,0': 0x14 },
  encoderLayout: { '0,0,0': 0x81, '0,0,1': 0x80 },
  macros: [0x41, 0, 0],
  macroJson: [[['text', 'A']], []],
  layoutOptions: 1,
  tapDance: [],
  combo: [combo(0x14)],
  keyOverride: [],
  altRepeatKey: [],
  qmkSettings: { '7': [150, 0] },
}

/** A keyboard with two layers of one key and one encoder, two combos and
 *  three macros in 8 bytes. */
const KEYBOARD: Partial<KeyboardState> = {
  uid: '0x1',
  vialProtocol: 6,
  layers: 2,
  rows: 1,
  cols: 1,
  encoderCount: 1,
  keymap: new Map([['0,0,0', 4], ['1,0,0', 5]]),
  encoderLayout: new Map([['0,0,0', 6], ['0,0,1', 7], ['1,0,0', 8], ['1,0,1', 9]]),
  macroCount: 3,
  macroBufferSize: 8,
  macroBuffer: [0x58, 0, 0x59, 0, 0x5a, 0, 0, 0],
  comboEntries: [combo(1), combo(2)],
  supportedQsids: new Set([7, 2]),
  qmkSettingsValues: { '7': [200, 0], '2': [50, 0] },
  layerNames: ['Base', 'Nav'],
  unlockStatus: { unlocked: true, inProgress: false, keys: [] },
}

const api = {
  setKeycode: vi.fn(async () => {}),
  setEncoder: vi.fn(async () => {}),
  setMacroBuffer: vi.fn(async () => {}),
  setLayoutOptions: vi.fn(async () => {}),
  setTapDance: vi.fn(async () => {}),
  setCombo: vi.fn(async () => {}),
  setKeyOverride: vi.fn(async () => {}),
  setAltRepeatKey: vi.fn(async () => {}),
  qmkSettingsSet: vi.fn(async () => {}),
}
const saveLayerNames = vi.fn()
const onUnlock = vi.fn()

function useHarness(initial?: Partial<KeyboardState>) {
  const [state, setState] = useState<KeyboardState>({ ...emptyState(), ...KEYBOARD, ...initial })
  const stateRef = useRef(state)
  stateRef.current = state
  const persistence = useKeyboardPersistence(
    setState,
    { stateRef, qmkSettingsBaselineRef: useRef({}), saveLayerNamesRef: useRef(saveLayerNames) },
    vi.fn(),
    useRef<BootGuardRef>({ onUnlock }),
    async () => {},
  )
  return { state, ...persistence }
}

async function apply(file: Partial<VilFile>, initial?: Partial<KeyboardState>) {
  const { result } = renderHook(() => useHarness(initial))
  let outcome: ApplyVilResult | undefined
  await act(async () => { outcome = await result.current.applyVilFile({ ...FILE, ...file }) })
  return { outcome, hook: result, state: result.current.state }
}

const originalVialAPI = window.vialAPI
beforeEach(() => {
  vi.clearAllMocks()
  window.vialAPI = api as unknown as typeof window.vialAPI
})
afterEach(() => { window.vialAPI = originalVialAPI })

describe('applyVilFile layer names', () => {
  it('keeps the current names when the file has none', async () => {
    const { state } = await apply({})
    expect(state.layerNames).toEqual(['Base', 'Nav'])
    expect(saveLayerNames).not.toHaveBeenCalled()
  })

  it('keeps the current names in a session without a keyboard too', async () => {
    const { state } = await apply({}, { isDummy: true })
    expect(state.layerNames).toEqual(['Base', 'Nav'])
    expect(saveLayerNames).not.toHaveBeenCalled()
  })

  it('takes the names the file has, empty ones included, and keeps the rest', async () => {
    const { state } = await apply({ layerNames: [''] })
    expect(state.layerNames).toEqual(['', 'Nav'])
    expect(saveLayerNames).toHaveBeenCalledWith(['', 'Nav'], [0])
  })
})

describe('applyVilFile macros', () => {
  it('writes the whole buffer, so that no old macro is left on the keyboard', async () => {
    const { state } = await apply({})
    expect(api.setMacroBuffer).toHaveBeenCalledExactlyOnceWith([0x41, 0, 0, 0, 0, 0, 0, 0])
    expect(state.macroBuffer).toEqual([0x41, 0, 0, 0, 0, 0, 0, 0])
    expect(state.parsedMacros).toEqual([[{ type: 'text', text: 'A' }], [], []])
  })

  it('takes a longer buffer whose macros fit', async () => {
    const { outcome, state } = await apply({ macros: [0x41, 0, ...new Array<number>(20).fill(0)] })
    expect(outcome).toEqual({ ok: true })
    expect(state.macroBuffer).toEqual([0x41, 0, 0, 0, 0, 0, 0, 0])
  })

  it('leaves out the macros the keyboard has no number for', async () => {
    const { state } = await apply({
      macros: [0x41, 0, 0x42, 0, 0x43, 0, 0x44, 0x44, 0x44, 0],
      macroJson: [[['text', 'A']], [['text', 'B']], [['text', 'C']], [['text', 'DDD']]],
    })
    expect(state.macroBuffer).toEqual([0x41, 0, 0x42, 0, 0x43, 0, 0, 0])
    expect(state.parsedMacros).toHaveLength(3)
  })

  it('does not read the bytes after the last macro of the file as macros', async () => {
    const { state } = await apply({ macros: [0x41, 0, 0, 0xff, 0xff, 0xff, 0xff, 0xff] })
    expect(state.macroBuffer).toEqual([0x41, 0, 0, 0, 0, 0, 0, 0])
  })

  it('shows the macros of the bytes when the file names none', async () => {
    const { state } = await apply({ macros: [0x42, 0], macroJson: [] })
    expect(state.macroBuffer).toEqual([0x42, 0, 0, 0, 0, 0, 0, 0])
    expect(state.parsedMacros).toBeNull()
  })

  it('takes macros that fill the buffer up to their last 0 byte', async () => {
    const { outcome } = await apply({ macros: [0x41, 0x41, 0x41, 0x41, 0x41, 0x41, 0x41, 0], macroJson: undefined })
    expect(outcome).toEqual({ ok: true })
    expect(api.setMacroBuffer).toHaveBeenCalledWith([0x41, 0x41, 0x41, 0x41, 0x41, 0x41, 0x41, 0])
  })

  it('refuses macros that do not fit before the unlock and the first write', async () => {
    const { outcome, state } = await apply(
      { macros: [...new Array<number>(8).fill(0x41), 0], macroJson: undefined },
      { unlockStatus: { unlocked: false, inProgress: false, keys: [] } },
    )
    expect(outcome).toEqual({ ok: false, reason: 'macrosTooLarge' })
    expect(onUnlock).not.toHaveBeenCalled()
    for (const write of Object.values(api)) expect(write).not.toHaveBeenCalled()
    expect(state.keymap.get('0,0,0')).toBe(4)
    expect(state.keymapRestoreSeq).toBe(0)
  })
})

describe('applyVilFile with a file of another size than the keyboard', () => {
  it('keeps what a smaller file does not have', async () => {
    const { hook, state } = await apply({ encoderLayout: {}, combo: [combo(0x14)] })
    expect(Object.fromEntries(state.keymap)).toEqual({ '0,0,0': 0x14, '1,0,0': 5 })
    expect(state.encoderLayout).toEqual(KEYBOARD.encoderLayout)
    expect(state.comboEntries).toEqual([combo(0x14), combo(2)])
    expect(state.qmkSettingsValues).toEqual({ '7': [150, 0], '2': [50, 0] })
    // The next save has them all.
    expect(hook.current.serialize()).toMatchObject({
      keymap: { '0,0,0': 0x14, '1,0,0': 5 },
      combo: [combo(0x14), combo(2)],
      qmkSettings: { '7': [150, 0], '2': [50, 0] },
    })
  })

  it('writes and takes over only what the keyboard has', async () => {
    const { state } = await apply({
      keymap: { '0,0,0': 0x14, '2,0,0': 0x15, '0,0,1': 0x16 },
      encoderLayout: { '0,0,0': 0x81, '0,0,1': -1, '0,1,0': 0x82 },
      combo: [combo(0x14), combo(0x15), combo(0x16)],
      tapDance: [{ onTap: 4, onHold: 0, onDoubleTap: 0, onTapHold: 0, tappingTerm: 200 }],
      qmkSettings: { '7': [150, 0], '99': [1] },
    })
    expect(api.setKeycode.mock.calls).toEqual([[0, 0, 0, 0x14]])
    expect(api.setEncoder.mock.calls).toEqual([[0, 0, 0, 0x81]])
    expect(api.setCombo).toHaveBeenCalledTimes(2)
    expect(api.setTapDance).not.toHaveBeenCalled()
    expect(api.qmkSettingsSet.mock.calls).toEqual([[7, [150, 0]]])
    expect([...state.keymap.keys()]).toEqual(['0,0,0', '1,0,0'])
    expect(state.comboEntries).toEqual([combo(0x14), combo(0x15)])
    expect(state.tapDanceEntries).toEqual([])
  })

  it('fills up a QMK setting of a snapshot that has too few bytes', async () => {
    const { state } = await apply({ qmkSettings: { '7': [150] } })
    expect(api.qmkSettingsSet.mock.calls).toEqual([[7, [150, 0]]])
    expect(resolveTappingTermMs(state.qmkSettingsValues)).toBe(150)
  })

  it('leaves the macros alone on a keyboard without macros', async () => {
    const { outcome } = await apply({}, { macroCount: 0, macroBufferSize: 0, macroBuffer: [] })
    expect(outcome).toEqual({ ok: true })
    expect(api.setMacroBuffer).not.toHaveBeenCalled()
  })

  it('puts back everything when a restore after a smaller file fails', async () => {
    const { hook } = await apply({})
    vi.clearAllMocks()
    api.setLayoutOptions.mockRejectedValueOnce(new Error('write failed'))
    await act(async () => {
      expect(await hook.current.applyVilFile({ ...FILE, keymap: { '0,0,0': 0x20, '1,0,0': 0x21 } })).toEqual({ ok: false, rolledBack: true })
    })
    expect(api.setKeycode).toHaveBeenLastCalledWith(1, 0, 0, 5)
  })

  it('replaces everything in a session without a keyboard', async () => {
    const { state } = await apply({ keymap: { '2,0,0': 0x15 } }, { isDummy: true })
    expect(Object.fromEntries(state.keymap)).toEqual({ '2,0,0': 0x15 })
    expect(state.comboEntries).toEqual([combo(0x14)])
    expect(state.macroBuffer).toEqual(FILE.macros)
  })
})

describe('applyVilFile – macro text that only the bytes hold', () => {
  it('shows it as the keyboard holds it, not as an empty macro', async () => {
    const { result } = renderHook(() => useHarness())
    await act(async () => {
      await result.current.applyVilFile({ ...FILE, macros: [0x61, 0x0a, 0, 0], macroJson: [[['text', 'a\n']], []] })
    })
    expect(result.current.state.parsedMacros?.[0]).toEqual([{ type: 'text', text: 'a\n' }])
  })
})
