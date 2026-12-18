// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

// A keymap write that resolves updates `stateRef` itself, so a read made
// right after it — before React renders the new state and the render copies
// it into `stateRef` — already sees the written keycode.

import { describe, it, expect, vi, beforeEach } from 'vitest'
import { renderHook } from '@testing-library/react'
import type React from 'react'
import { useKeyboardSetters } from '../useKeyboardSetters'
import { emptyState, BulkKeyWriteError } from '../keyboard-types'
import type { BootGuardRef, KeyboardState } from '../keyboard-types'

const mockSetKeycode = vi.fn<() => Promise<void>>()
const mockSetEncoder = vi.fn<() => Promise<void>>()

beforeEach(() => {
  mockSetKeycode.mockReset().mockResolvedValue(undefined)
  mockSetEncoder.mockReset().mockResolvedValue(undefined)
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  ;(window as any).vialAPI = { setKeycode: mockSetKeycode, setEncoder: mockSetEncoder }
})

/** `setState` only records the update: no render has run yet. */
function renderUnrendered() {
  const stateRef = {
    current: {
      ...emptyState(), isDummy: false, unlockStatus: { unlocked: true, inProgress: false, keys: [] },
      keymap: new Map([['0,0,0', 4], ['0,0,1', 5]]), encoderLayout: new Map([['0,0,0', 6]]),
    },
  } as React.MutableRefObject<KeyboardState>
  const setState = vi.fn()
  const bootGuardRef = { current: { onUnlock: null } } as React.MutableRefObject<BootGuardRef>
  const { result } = renderHook(() => useKeyboardSetters(
    setState, stateRef, vi.fn(), { current: null }, bootGuardRef, () => Promise.resolve(),
  ))
  return { setters: result.current, stateRef }
}

describe('useKeyboardSetters — stateRef holds a write as soon as it resolves', () => {
  it('setKey', async () => {
    const { setters, stateRef } = renderUnrendered()
    await setters.setKey(0, 0, 0, 7)
    expect(stateRef.current.keymap.get('0,0,0')).toBe(7)
    expect(stateRef.current.keymap.get('0,0,1')).toBe(5)
  })

  it('setKeysBulk', async () => {
    const { setters, stateRef } = renderUnrendered()
    await setters.setKeysBulk([{ layer: 0, row: 0, col: 0, keycode: 8 }, { layer: 0, row: 0, col: 1, keycode: 9 }])
    expect(stateRef.current.keymap.get('0,0,0')).toBe(8)
    expect(stateRef.current.keymap.get('0,0,1')).toBe(9)
  })

  it('setKeysBulk that lands only a prefix', async () => {
    const { setters, stateRef } = renderUnrendered()
    mockSetKeycode.mockResolvedValueOnce(undefined).mockRejectedValueOnce(new Error('device write failed'))
    await expect(setters.setKeysBulk([
      { layer: 0, row: 0, col: 0, keycode: 8 }, { layer: 0, row: 0, col: 1, keycode: 9 },
    ])).rejects.toBeInstanceOf(BulkKeyWriteError)
    expect(stateRef.current.keymap.get('0,0,0')).toBe(8)
    expect(stateRef.current.keymap.get('0,0,1')).toBe(5)
  })

  it('setEncoder', async () => {
    const { setters, stateRef } = renderUnrendered()
    await setters.setEncoder(0, 0, 0, 10)
    expect(stateRef.current.encoderLayout.get('0,0,0')).toBe(10)
  })

  it('a failed setKey leaves stateRef alone', async () => {
    const { setters, stateRef } = renderUnrendered()
    mockSetKeycode.mockRejectedValueOnce(new Error('device write failed'))
    await expect(setters.setKey(0, 0, 0, 7)).rejects.toThrow('device write failed')
    expect(stateRef.current.keymap.get('0,0,0')).toBe(4)
  })
})
