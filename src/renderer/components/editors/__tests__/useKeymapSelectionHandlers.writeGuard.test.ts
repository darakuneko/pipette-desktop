// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

// The single-slot writes (picker pick, popover confirms, modifier mask) and
// the shared busy flag (paste, drag to swap, undo/redo) never overlap: a
// write of either kind that starts while the other runs is ignored with no
// side effects.

import { useRef } from 'react'
import { describe, it, expect, vi } from 'vitest'
import { renderHook, act } from '@testing-library/react'
import { useKeymapSelectionHandlers } from '../useKeymapSelectionHandlers'
import { useKeymapMultiSelect } from '../useKeymapMultiSelect'
import { useKeymapHistory } from '../useKeymapHistory'
import type { UseKeymapSelectionOptions } from '../useKeymapSelectionHandlers'
import type { KleKey } from '../../../../shared/kle/types'
import type { Keycode } from '../../../../shared/keycodes/keycodes'

const KEY_DEFAULTS: KleKey = {
  x: 0, y: 0, width: 1, height: 1, row: 0, col: 0,
  encoderIdx: -1, encoderDir: -1, layoutIndex: -1, layoutOption: -1,
  decal: false, labels: [], x2: 0, y2: 0, width2: 1, height2: 1,
  rotation: 0, rotationX: 0, rotationY: 0, color: '',
  textColor: [], textSize: [], nub: false, stepped: false, ghost: false,
}
const makeKey = (row: number, col: number): KleKey => ({ ...KEY_DEFAULTS, row, col })
const ENCODER = { ...KEY_DEFAULTS, encoderIdx: 0 }
const RECT = { top: 0, left: 0, bottom: 0, right: 0, width: 0, height: 0, x: 0, y: 0, toJSON: () => ({}) } as DOMRect
const KC_A = { qmkId: 'KC_A' } as Keycode
const LIVE = { keymap: new Map([['0,0,0', 4], ['0,0,1', 5]]), encoderLayout: new Map([['0,0,0', 6]]) }

type Overrides = Partial<Omit<UseKeymapSelectionOptions, 'multiSelect' | 'history'>>

function renderHarness(overrides: Overrides & { onSetKey?: ReturnType<typeof vi.fn> } = {}) {
  const onSetKey = overrides.onSetKey ?? vi.fn().mockResolvedValue(undefined)
  const onSetEncoder = vi.fn().mockResolvedValue(undefined)
  const onSetKeysBulk = vi.fn().mockResolvedValue(undefined)
  const rendered = renderHook(() => {
    const hasActiveSingleSelectionRef = useRef(false)
    const multiSelect = useKeymapMultiSelect({ hasActiveSingleSelectionRef })
    const history = useKeymapHistory(100)
    const handlers = useKeymapSelectionHandlers({
      keymap: LIVE.keymap,
      encoderLayout: LIVE.encoderLayout,
      readKeymap: () => LIVE,
      currentLayer: 0,
      advancableKeys: [makeKey(0, 0), makeKey(0, 1)],
      autoAdvance: true,
      multiSelect, history,
      ...overrides,
      onSetKey, onSetKeysBulk, onSetEncoder,
    })
    return { history, ...handlers }
  })
  return { ...rendered, onSetKey, onSetEncoder, onSetKeysBulk }
}

function deferred(): { promise: Promise<void>; resolve: () => void } {
  let resolve: () => void = () => {}
  const promise = new Promise<void>((r) => { resolve = r })
  return { promise, resolve }
}

/** Holds the shared busy flag the way a paste or swap does. */
function holdBusy(result: { current: { runCopy: (fn: () => Promise<void>) => Promise<boolean> } }) {
  const hold = deferred()
  let done: Promise<boolean> = Promise.resolve(true)
  act(() => { done = result.current.runCopy(() => hold.promise) })
  return async () => { await act(async () => { hold.resolve(); await done }) }
}

describe('useKeymapSelectionHandlers — single writes while the busy flag is set', () => {
  it('ignores a picker pick on a selected key: no write, no history, the selection stays', async () => {
    const { result, onSetKey } = renderHarness()
    act(() => { result.current.handleKeyClick(makeKey(0, 0), false) })
    const release = holdBusy(result)

    await act(async () => { await result.current.handleKeycodeSelect(KC_A) })

    expect(onSetKey).not.toHaveBeenCalled()
    expect(result.current.history.canUndo).toBe(false)
    expect(result.current.selectedKey).toEqual({ row: 0, col: 0 })
    await release()
  })

  it('ignores a picker pick on a selected encoder', async () => {
    const { result, onSetEncoder } = renderHarness()
    act(() => { result.current.handleEncoderClick(ENCODER, 0, false) })
    const release = holdBusy(result)

    await act(async () => { await result.current.handleKeycodeSelect(KC_A) })

    expect(onSetEncoder).not.toHaveBeenCalled()
    expect(result.current.history.canUndo).toBe(false)
    await release()
  })

  it.each([
    ['a keycode pick', (r: ReturnType<typeof renderHarness>['result']) => r.current.handlePopoverKeycodeSelect(KC_A)],
    ['a raw keycode', (r: ReturnType<typeof renderHarness>['result']) => r.current.handlePopoverRawKeycodeSelect(7, true)],
    ['a modifier mask change', (r: ReturnType<typeof renderHarness>['result']) => r.current.handlePopoverModMaskChange(1)],
  ])('ignores %s in the key popover: no write, no history, the popover stays', async (_name, confirm) => {
    const { result, onSetKey } = renderHarness()
    act(() => { result.current.handleKeyDoubleClick(makeKey(0, 0), RECT, false) })
    const popover = result.current.popoverState
    const release = holdBusy(result)

    await act(async () => { await confirm(result) })

    expect(onSetKey).not.toHaveBeenCalled()
    expect(result.current.history.canUndo).toBe(false)
    expect(result.current.popoverState).toBe(popover)
    expect(result.current.selectedKey).toEqual({ row: 0, col: 0 })
    await release()
  })

  it('reports single writes as blocked while the busy flag is set', async () => {
    const { result } = renderHarness()
    expect(result.current.canWrite('single')).toBe(true)
    const release = holdBusy(result)
    expect(result.current.canWrite('single')).toBe(false)
    expect(result.current.canWrite('copy')).toBe(false)
    await release()
    expect(result.current.canWrite('single')).toBe(true)
    expect(result.current.canWrite('copy')).toBe(true)
  })

  it('ignores a confirm in the encoder popover', async () => {
    const { result, onSetEncoder } = renderHarness()
    act(() => { result.current.handleEncoderDoubleClick(ENCODER, 0, RECT, false) })
    const release = holdBusy(result)

    await act(async () => { await result.current.handlePopoverRawKeycodeSelect(7, true) })

    expect(onSetEncoder).not.toHaveBeenCalled()
    expect(result.current.popoverState).not.toBeNull()
    await release()
  })
})

describe('useKeymapSelectionHandlers — busy-flag writes while a single write is in flight', () => {
  async function startPendingPick() {
    const write = deferred()
    const h = renderHarness({ onSetKey: vi.fn(() => write.promise) })
    act(() => { h.result.current.handleKeyClick(makeKey(0, 0), false) })
    let pick: Promise<void> = Promise.resolve()
    act(() => { pick = h.result.current.handleKeycodeSelect(KC_A) })
    return { ...h, finish: async () => { await act(async () => { write.resolve(); await pick }) } }
  }

  it('reports busy-flag writes as blocked and single writes as allowed', async () => {
    const { result, finish } = await startPendingPick()
    expect(result.current.canWrite('copy')).toBe(false)
    expect(result.current.canWrite('single')).toBe(true)
    await finish()
    expect(result.current.canWrite('copy')).toBe(true)
  })

  it('ignores a runCopy (paste / swap) without running it', async () => {
    const { result, finish } = await startPendingPick()
    const fn = vi.fn().mockResolvedValue(undefined)

    await act(async () => { await result.current.runCopy(fn) })

    expect(fn).not.toHaveBeenCalled()
    await finish()
    await act(async () => { await result.current.runCopy(fn) })
    expect(fn).toHaveBeenCalledTimes(1)
  })

  it('ignores an undo, then undoes the pick once it has landed', async () => {
    const { result, onSetKey, finish } = await startPendingPick()
    act(() => { result.current.history.push({ kind: 'key', layer: 0, row: 0, col: 1, oldKeycode: 9, newKeycode: 5 }) })

    await act(async () => { await result.current.handleUndo() })
    expect(onSetKey).toHaveBeenCalledTimes(1)

    await finish()
    onSetKey.mockClear()
    onSetKey.mockResolvedValue(undefined)
    await act(async () => { await result.current.handleUndo() })
    expect(onSetKey).toHaveBeenCalledWith(0, 0, 0, 4)
  })

  it('releases the in-flight count when the write fails', async () => {
    const h = renderHarness({ onSetKey: vi.fn().mockRejectedValue(new Error('Unlock cancelled')) })
    act(() => { h.result.current.handleKeyClick(makeKey(0, 0), false) })
    await act(async () => { await expect(h.result.current.handleKeycodeSelect(KC_A)).rejects.toThrow('Unlock cancelled') })
    const fn = vi.fn().mockResolvedValue(undefined)

    await act(async () => { await h.result.current.runCopy(fn) })

    expect(fn).toHaveBeenCalledTimes(1)
  })
})
