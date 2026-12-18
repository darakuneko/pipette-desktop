// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { describe, it, expect, vi, beforeEach } from 'vitest'
import { renderHook, act } from '@testing-library/react'
import { useKeymapKeySwap, type UseKeymapKeySwapOptions } from '../use-keymap-key-swap'
import { useKeymapHistory } from '../useKeymapHistory'
import { useKeymapHistoryActions } from '../use-keymap-history-actions'
import { useKeymapWriteGuard } from '../use-keymap-write-guard'
import { BulkKeyWriteError } from '../../../hooks/useKeyboard'
import type { BulkKeyEntry } from '../../../hooks/useKeyboard'
import type { KeySwapSlot } from '../../keyboard/key-slot'

const QK_BOOT = 0x7c00

const KEY_A: KeySwapSlot = { kind: 'key', row: 0, col: 0 }
const KEY_B: KeySwapSlot = { kind: 'key', row: 0, col: 1 }
const ENC_CW: KeySwapSlot = { kind: 'encoder', idx: 0, dir: 0 }
const ENC_CCW: KeySwapSlot = { kind: 'encoder', idx: 0, dir: 1 }

function makeRunCopy() {
  let busy = false
  return vi.fn(async (fn: () => Promise<void>) => {
    if (busy) return false
    busy = true
    try { await fn() } finally { busy = false }
    return true
  })
}

type TestOverrides = Partial<UseKeymapKeySwapOptions> & {
  keymap?: Map<string, number>
  encoderLayout?: Map<string, number>
}

function baseOptions({ keymap, encoderLayout, ...overrides }: TestOverrides = {}): UseKeymapKeySwapOptions {
  const live = {
    keymap: keymap ?? new Map([['0,0,0', 4], ['0,0,1', 5], ['1,0,0', 30], ['1,0,1', 31]]),
    encoderLayout: encoderLayout ?? new Map([['0,0,0', 0x80], ['0,0,1', 0x81]]),
  }
  return {
    readKeymap: () => live,
    currentLayer: 0,
    onSetKeysBulk: vi.fn().mockResolvedValue(undefined),
    onSetEncoder: vi.fn().mockResolvedValue(undefined),
    history: { push: vi.fn() },
    runCopy: makeRunCopy(),
    getSelectionEpoch: () => 0,
    onDeselect: vi.fn(),
    popoverState: null,
    closePopover: vi.fn(),
    onSwapped: vi.fn(),
    ...overrides,
  }
}

async function swap(opts: UseKeymapKeySwapOptions, from: KeySwapSlot, to: KeySwapSlot) {
  const { result } = renderHook(() => useKeymapKeySwap(opts))
  act(() => { result.current.onPress() })
  await act(async () => { await result.current.onSwap(from, to) })
  return result
}

describe('useKeymapKeySwap', () => {
  beforeEach(() => { vi.restoreAllMocks() })

  it('swaps two keys with one bulk write and one batch history entry', async () => {
    const opts = baseOptions()
    await swap(opts, KEY_A, KEY_B)
    expect(opts.onDeselect).toHaveBeenCalledTimes(1)
    expect(opts.onSetKeysBulk).toHaveBeenCalledWith([
      { layer: 0, row: 0, col: 0, keycode: 5 },
      { layer: 0, row: 0, col: 1, keycode: 4 },
    ])
    expect(opts.onSetEncoder).not.toHaveBeenCalled()
    const entries = [
      { kind: 'key', layer: 0, row: 0, col: 0, oldKeycode: 4, newKeycode: 5 },
      { kind: 'key', layer: 0, row: 0, col: 1, oldKeycode: 5, newKeycode: 4 },
    ]
    expect(opts.history.push).toHaveBeenCalledTimes(1)
    expect(opts.history.push).toHaveBeenCalledWith({ kind: 'batch', entries })
    expect(opts.onSwapped).toHaveBeenCalledWith(entries)
  })

  it('swaps a key with an encoder direction', async () => {
    const opts = baseOptions()
    await swap(opts, KEY_A, ENC_CCW)
    expect(opts.onSetKeysBulk).toHaveBeenCalledWith([{ layer: 0, row: 0, col: 0, keycode: 0x81 }])
    expect(opts.onSetEncoder).toHaveBeenCalledWith(0, 0, 1, 4)
    expect(opts.history.push).toHaveBeenCalledWith({
      kind: 'batch',
      entries: [
        { kind: 'key', layer: 0, row: 0, col: 0, oldKeycode: 4, newKeycode: 0x81 },
        { kind: 'encoder', layer: 0, idx: 0, dir: 1, oldKeycode: 0x81, newKeycode: 4 },
      ],
    })
  })

  it('swaps two encoder directions without a key write', async () => {
    const opts = baseOptions()
    await swap(opts, ENC_CW, ENC_CCW)
    expect(opts.onSetKeysBulk).not.toHaveBeenCalled()
    expect(opts.onSetEncoder).toHaveBeenNthCalledWith(1, 0, 0, 0, 0x81)
    expect(opts.onSetEncoder).toHaveBeenNthCalledWith(2, 0, 0, 1, 0x80)
    expect(opts.history.push).toHaveBeenCalledTimes(1)
  })

  it('swaps whole keycodes on the current layer, read at the drop', async () => {
    const keymap = new Map([['1,0,0', 30], ['1,0,1', 31]])
    const opts = baseOptions({ currentLayer: 1, keymap })
    const { result } = renderHook(() => useKeymapKeySwap(opts))
    act(() => { result.current.onPress() })
    // A write that landed after the press, with no render since.
    keymap.set('1,0,0', 0x4104)
    await act(async () => { await result.current.onSwap(KEY_A, KEY_B) })
    expect(opts.onSetKeysBulk).toHaveBeenCalledWith([
      { layer: 1, row: 0, col: 0, keycode: 31 },
      { layer: 1, row: 0, col: 1, keycode: 0x4104 },
    ])
  })

  it('keeps one identity across re-renders with new options', () => {
    const opts = baseOptions()
    const { result, rerender } = renderHook((o: UseKeymapKeySwapOptions) => useKeymapKeySwap(o), { initialProps: opts })
    const first = result.current
    rerender({ ...opts, readKeymap: () => opts.readKeymap(), currentLayer: 1 })
    expect(result.current).toBe(first)
  })

  it.each([
    ['the same slot', KEY_A, KEY_A, undefined],
    ['equal keycodes', KEY_A, KEY_B, new Map([['0,0,0', 4], ['0,0,1', 4]])],
  ])('does nothing for %s', async (_name, from, to, keymap) => {
    const opts = baseOptions(keymap ? { keymap } : {})
    await swap(opts, from, to)
    expect(opts.onSetKeysBulk).not.toHaveBeenCalled()
    expect(opts.onSetEncoder).not.toHaveBeenCalled()
    expect(opts.history.push).not.toHaveBeenCalled()
    expect(opts.onDeselect).not.toHaveBeenCalled()
  })

  it('aborts when the layer changed after the press (e.g. an auto-switching layer preview before the drag threshold)', async () => {
    const opts = baseOptions()
    const { result, rerender } = renderHook((o: UseKeymapKeySwapOptions) => useKeymapKeySwap(o), { initialProps: opts })
    act(() => { result.current.onPress() })
    rerender({ ...opts, currentLayer: 1 })
    await act(async () => { await result.current.onSwap(KEY_A, KEY_B) })
    expect(opts.onSetKeysBulk).not.toHaveBeenCalled()
    expect(opts.history.push).not.toHaveBeenCalled()
  })

  it('pushes only the landed key write when the bulk write fails part-way', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {})
    const opts = baseOptions({ onSetKeysBulk: vi.fn().mockRejectedValue(new BulkKeyWriteError(1, new Error('hid'))) })
    await swap(opts, KEY_A, KEY_B)
    expect(opts.history.push).toHaveBeenCalledWith({
      kind: 'batch',
      entries: [{ kind: 'key', layer: 0, row: 0, col: 0, oldKeycode: 4, newKeycode: 5 }],
    })
  })

  it('pushes the key write when the encoder write after it fails', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {})
    const opts = baseOptions({ onSetEncoder: vi.fn().mockRejectedValue(new Error('hid')) })
    await swap(opts, KEY_A, ENC_CW)
    expect(opts.history.push).toHaveBeenCalledWith({
      kind: 'batch',
      entries: [{ kind: 'key', layer: 0, row: 0, col: 0, oldKeycode: 4, newKeycode: 0x80 }],
    })
  })

  it('pushes nothing and keeps the selection when no write landed (e.g. a cancelled unlock)', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {})
    const opts = baseOptions({ onSetKeysBulk: vi.fn().mockRejectedValue(new BulkKeyWriteError(0, new Error('cancelled'))) })
    await swap(opts, KEY_A, KEY_B)
    expect(opts.history.push).not.toHaveBeenCalled()
    expect(opts.onSwapped).not.toHaveBeenCalled()
    expect(opts.onDeselect).not.toHaveBeenCalled()
  })

  it('clears the selection once the writes land, and when only some of them land', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {})
    const onSetKeysBulk = vi.fn(async () => { expect(opts.onDeselect).not.toHaveBeenCalled() })
    const opts = baseOptions({ onSetKeysBulk })
    await swap(opts, KEY_A, KEY_B)
    expect(opts.onDeselect).toHaveBeenCalledTimes(1)

    const partial = baseOptions({ onSetKeysBulk: vi.fn().mockRejectedValue(new BulkKeyWriteError(1, new Error('hid'))) })
    await swap(partial, KEY_A, KEY_B)
    expect(partial.onDeselect).toHaveBeenCalledTimes(1)
  })

  it('closes a popover opened on a swapped slot while the writes were landing', async () => {
    let epoch = 3
    const opts = baseOptions({ getSelectionEpoch: () => epoch, onSetKeysBulk: vi.fn(async () => { epoch = 4 }) })
    const { result, rerender } = renderHook((o: UseKeymapKeySwapOptions) => useKeymapKeySwap(o), { initialProps: opts })
    rerender({ ...opts, popoverState: { anchorRect: {} as DOMRect, kind: 'encoder', idx: 0, dir: 1, maskClicked: false } })
    act(() => { result.current.onPress() })
    await act(async () => { await result.current.onSwap(KEY_A, ENC_CCW) })
    expect(opts.onDeselect).not.toHaveBeenCalled()
    expect(opts.closePopover).toHaveBeenCalledTimes(1)
  })

  it('leaves a popover on another slot open', async () => {
    let epoch = 3
    const opts = baseOptions({ getSelectionEpoch: () => epoch, onSetKeysBulk: vi.fn(async () => { epoch = 4 }) })
    const { result, rerender } = renderHook((o: UseKeymapKeySwapOptions) => useKeymapKeySwap(o), { initialProps: opts })
    rerender({ ...opts, popoverState: { anchorRect: {} as DOMRect, kind: 'key', row: 0, col: 2, maskClicked: false } })
    act(() => { result.current.onPress() })
    await act(async () => { await result.current.onSwap(KEY_A, KEY_B) })
    expect(opts.closePopover).not.toHaveBeenCalled()
  })

  it('leaves a popover on a swapped position open once it is on another layer', async () => {
    let epoch = 3
    const opts = baseOptions({ getSelectionEpoch: () => epoch, onSetKeysBulk: vi.fn(async () => { epoch = 4 }) })
    const { result, rerender } = renderHook((o: UseKeymapKeySwapOptions) => useKeymapKeySwap(o), { initialProps: opts })
    act(() => { result.current.onPress() })
    let pending: Promise<void> = Promise.resolve()
    act(() => { pending = result.current.onSwap(KEY_A, KEY_B) })
    // The sidebar switched the editor to layer 1 with the popover open on
    // a swapped position before the layer-0 writes landed.
    rerender({ ...opts, currentLayer: 1, popoverState: { anchorRect: {} as DOMRect, kind: 'key', row: 0, col: 1, maskClicked: false } })
    await act(async () => { await pending })
    expect(opts.history.push).toHaveBeenCalledTimes(1)
    expect(opts.closePopover).not.toHaveBeenCalled()
  })

  it('keeps a selection made while the writes were landing', async () => {
    let epoch = 3
    const opts = baseOptions({ getSelectionEpoch: () => epoch, onSetKeysBulk: vi.fn(async () => { epoch = 4 }) })
    await swap(opts, KEY_A, KEY_B)
    expect(opts.onSetKeysBulk).toHaveBeenCalledTimes(1)
    expect(opts.history.push).toHaveBeenCalledTimes(1)
    expect(opts.onDeselect).not.toHaveBeenCalled()
    expect(opts.onSwapped).toHaveBeenCalledTimes(1)
  })

  it('writes QK_BOOT through the gated setters', async () => {
    const opts = baseOptions({ keymap: new Map([['0,0,0', QK_BOOT], ['0,0,1', 5]]) })
    await swap(opts, KEY_A, ENC_CW)
    expect(opts.onSetKeysBulk).toHaveBeenCalledWith([{ layer: 0, row: 0, col: 0, keycode: 0x80 }])
    expect(opts.onSetEncoder).toHaveBeenCalledWith(0, 0, 0, QK_BOOT)
  })

  describe('a reset keycode on a locked keyboard', () => {
    // The editor's setters wait for the unlock before writing a reset
    // keycode and reject when it is cancelled; these mocks stand in for a
    // cancelled unlock. A write that resolves has landed.
    function cancelledUnlockWriters() {
      return {
        onSetKeysBulk: vi.fn(async (entries: BulkKeyEntry[]) => {
          if (entries.some((e) => e.keycode === QK_BOOT)) throw new BulkKeyWriteError(0, new Error('Unlock cancelled'))
        }),
        onSetEncoder: vi.fn(async (_layer: number, _idx: number, _dir: number, code: number) => {
          if (code === QK_BOOT) throw new Error('Unlock cancelled')
        }),
      }
    }

    it('asks for the unlock before any write when a key swaps QK_BOOT onto an encoder; cancelling writes nothing', async () => {
      vi.spyOn(console, 'error').mockImplementation(() => {})
      const writers = cancelledUnlockWriters()
      const opts = baseOptions({ keymap: new Map([['0,0,0', QK_BOOT], ['0,0,1', 5]]), ...writers })
      await swap(opts, KEY_A, ENC_CW)
      expect(writers.onSetKeysBulk).not.toHaveBeenCalled()
      expect(writers.onSetEncoder).toHaveBeenCalledTimes(1)
      expect(writers.onSetEncoder).toHaveBeenCalledWith(0, 0, 0, QK_BOOT)
      expect(opts.history.push).not.toHaveBeenCalled()
      expect(opts.onSwapped).not.toHaveBeenCalled()
    })

    it('asks for the unlock before any write when two encoder directions swap QK_BOOT; cancelling writes nothing', async () => {
      vi.spyOn(console, 'error').mockImplementation(() => {})
      const writers = cancelledUnlockWriters()
      const opts = baseOptions({ encoderLayout: new Map([['0,0,0', QK_BOOT], ['0,0,1', 0x81]]), ...writers })
      await swap(opts, ENC_CW, ENC_CCW)
      expect(writers.onSetEncoder).toHaveBeenCalledTimes(1)
      expect(writers.onSetEncoder).toHaveBeenCalledWith(0, 0, 1, QK_BOOT)
      expect(opts.history.push).not.toHaveBeenCalled()
      expect(opts.onSwapped).not.toHaveBeenCalled()
    })

    it('once unlocked, writes both slots as one history entry', async () => {
      const opts = baseOptions({ keymap: new Map([['0,0,0', QK_BOOT], ['0,0,1', 5]]) })
      await swap(opts, KEY_A, ENC_CW)
      const encoderWrite = vi.mocked(opts.onSetEncoder).mock.invocationCallOrder[0]
      const keyWrite = vi.mocked(opts.onSetKeysBulk).mock.invocationCallOrder[0]
      expect(encoderWrite).toBeLessThan(keyWrite)
      expect(opts.history.push).toHaveBeenCalledTimes(1)
      const entries = [
        { kind: 'encoder', layer: 0, idx: 0, dir: 0, oldKeycode: 0x80, newKeycode: QK_BOOT },
        { kind: 'key', layer: 0, row: 0, col: 0, oldKeycode: QK_BOOT, newKeycode: 0x80 },
      ]
      expect(opts.history.push).toHaveBeenCalledWith({ kind: 'batch', entries })
      expect(opts.onSwapped).toHaveBeenCalledWith(entries)
    })
  })

  it('ignores a swap while another write runs', async () => {
    let resolveWrite: () => void = () => {}
    const onSetKeysBulk = vi.fn(() => new Promise<void>((r) => { resolveWrite = r }))
    const opts = baseOptions({ onSetKeysBulk })
    const { result } = renderHook(() => useKeymapKeySwap(opts))
    act(() => { result.current.onPress() })
    let first: Promise<void> = Promise.resolve()
    act(() => { first = result.current.onSwap(KEY_A, KEY_B) })
    await act(async () => { await result.current.onSwap(KEY_A, ENC_CW) })
    expect(onSetKeysBulk).toHaveBeenCalledTimes(1)
    expect(opts.onSetEncoder).not.toHaveBeenCalled()
    await act(async () => { resolveWrite(); await first })
    expect(opts.history.push).toHaveBeenCalledTimes(1)
    // Only the swap that ran cleared the selection.
    expect(opts.onDeselect).toHaveBeenCalledTimes(1)
  })

  it('one undo restores both slots', async () => {
    const keymap = new Map([['0,0,0', 4], ['0,0,1', 5]])
    const encoderLayout = new Map([['0,0,0', 0x80]])
    const onSetKeysBulk = vi.fn(async (entries: BulkKeyEntry[]) => {
      for (const e of entries) keymap.set(`${e.layer},${e.row},${e.col}`, e.keycode)
    })
    const onSetEncoder = vi.fn(async (layer: number, idx: number, dir: number, code: number) => {
      encoderLayout.set(`${layer},${idx},${dir}`, code)
    })
    const { result } = renderHook(() => {
      const history = useKeymapHistory(100)
      const { runCopy } = useKeymapWriteGuard()
      const swapApi = useKeymapKeySwap(baseOptions({ keymap, encoderLayout, onSetKeysBulk, onSetEncoder, history, runCopy }))
      const actions = useKeymapHistoryActions({
        history, popoverState: null, currentLayer: 0,
        onSetKey: vi.fn(), onSetKeysBulk, onSetEncoder, runCopy,
        getPopoverEpoch: () => 0, closePopoverIfEpochMatches: () => {},
      })
      return { history, swapApi, actions }
    })
    act(() => { result.current.swapApi.onPress() })
    await act(async () => { await result.current.swapApi.onSwap(KEY_A, ENC_CW) })
    expect([keymap.get('0,0,0'), encoderLayout.get('0,0,0')]).toEqual([0x80, 4])
    await act(async () => { await result.current.actions.handleUndo() })
    expect([keymap.get('0,0,0'), encoderLayout.get('0,0,0')]).toEqual([4, 0x80])
    expect(result.current.history.canUndo).toBe(false)
  })
})
