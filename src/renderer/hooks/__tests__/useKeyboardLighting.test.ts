// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { describe, it, expect, vi, beforeEach } from 'vitest'
import { renderHook, act } from '@testing-library/react'
import { useKeyboardLighting } from '../useKeyboardLighting'
import { emptyState, type KeyboardState } from '../keyboard-types'

const mockSetVialRGBMode = vi.fn<(...args: number[]) => Promise<void>>()

beforeEach(() => {
  mockSetVialRGBMode.mockReset()
  mockSetVialRGBMode.mockResolvedValue(undefined)
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  ;(window as any).vialAPI = { setVialRGBMode: mockSetVialRGBMode }
})

/** The hook over a plain state object that setState updates in place,
 *  starting from a VialRGB keyboard read with the given brightness and maximum. */
function setup(vialRGBVal: number, vialRGBMaxBrightness: number) {
  const stateRef = {
    current: {
      ...emptyState(),
      vialRGBVersion: 1,
      vialRGBMode: 2,
      vialRGBSpeed: 10,
      vialRGBHue: 20,
      vialRGBSat: 30,
      vialRGBVal,
      vialRGBMaxBrightness,
    } as KeyboardState,
  }
  const setState = (update: KeyboardState | ((s: KeyboardState) => KeyboardState)) => {
    stateRef.current = typeof update === 'function' ? update(stateRef.current) : update
  }
  const { result } = renderHook(() => useKeyboardLighting(setState, stateRef, () => {}))
  return { lighting: result.current, stateRef }
}

describe('useKeyboardLighting — VialRGB brightness above the maximum', () => {
  it('setVialRGBMode sends and stores the stored brightness clamped to the maximum', async () => {
    const { lighting, stateRef } = setup(255, 200)
    await act(() => lighting.setVialRGBMode(3))
    expect(mockSetVialRGBMode).toHaveBeenCalledWith(3, 10, 20, 30, 200)
    expect(stateRef.current.vialRGBVal).toBe(200)
    expect(stateRef.current.vialRGBMode).toBe(3)
  })

  it('setVialRGBSpeed sends and stores the clamped brightness', async () => {
    const { lighting, stateRef } = setup(255, 200)
    await act(() => lighting.setVialRGBSpeed(50))
    expect(mockSetVialRGBMode).toHaveBeenCalledWith(2, 50, 20, 30, 200)
    expect(stateRef.current.vialRGBVal).toBe(200)
  })

  it('setVialRGBColor sends and stores the clamped brightness', async () => {
    const { lighting, stateRef } = setup(255, 200)
    await act(() => lighting.setVialRGBColor(40, 60))
    expect(mockSetVialRGBMode).toHaveBeenCalledWith(2, 10, 40, 60, 200)
    expect(stateRef.current.vialRGBVal).toBe(200)
  })

  it('setVialRGBBrightness above the maximum sends and stores the maximum', async () => {
    const { lighting, stateRef } = setup(100, 200)
    await act(() => lighting.setVialRGBBrightness(250))
    expect(mockSetVialRGBMode).toHaveBeenCalledWith(2, 10, 20, 30, 200)
    expect(stateRef.current.vialRGBVal).toBe(200)
  })

  it('setVialRGBHSV clamps the brightness it is given', async () => {
    const { lighting, stateRef } = setup(100, 200)
    await act(() => lighting.setVialRGBHSV(40, 60, 250))
    expect(mockSetVialRGBMode).toHaveBeenCalledWith(2, 10, 40, 60, 200)
    expect(stateRef.current.vialRGBVal).toBe(200)
  })

  it('setVialRGB clamps the brightness it is given', async () => {
    const { lighting, stateRef } = setup(255, 200)
    await act(() => lighting.setVialRGB(2, 50, 20, 30, 255))
    expect(mockSetVialRGBMode).toHaveBeenCalledWith(2, 50, 20, 30, 200)
    expect(stateRef.current.vialRGBVal).toBe(200)
  })

  it('a reported maximum of 0 sends brightness 0', async () => {
    const { lighting, stateRef } = setup(128, 0)
    await act(() => lighting.setVialRGBSpeed(50))
    expect(mockSetVialRGBMode).toHaveBeenCalledWith(2, 50, 20, 30, 0)
    expect(stateRef.current.vialRGBVal).toBe(0)
  })

  it('leaves a brightness at or below the maximum unchanged', async () => {
    const atMax = setup(200, 200)
    await act(() => atMax.lighting.setVialRGBSpeed(50))
    expect(mockSetVialRGBMode).toHaveBeenLastCalledWith(2, 50, 20, 30, 200)
    expect(atMax.stateRef.current.vialRGBVal).toBe(200)

    const below = setup(100, 200)
    await act(() => below.lighting.setVialRGBBrightness(150))
    expect(mockSetVialRGBMode).toHaveBeenLastCalledWith(2, 10, 20, 30, 150)
    expect(below.stateRef.current.vialRGBVal).toBe(150)
  })
})
