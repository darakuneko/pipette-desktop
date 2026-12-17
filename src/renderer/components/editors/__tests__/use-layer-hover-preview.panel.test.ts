// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

// Layer hover preview started from a layer number in the layer panel.

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { renderHook, act } from '@testing-library/react'
import { useLayerHoverPreview, type UseLayerHoverPreviewOptions } from '../use-layer-hover-preview'
import { SHARED_BUBBLE_OPEN_DELAY_MS } from '../../../hooks/use-shared-hover-bubble'
import type { KleKey } from '../../../../shared/kle/types'

const CODES: Record<number, string> = {
  1: 'MO(1)',
  10: 'KC_A',
  11: 'KC_1',
  12: 'KC_2',
}

vi.mock('../../../../shared/keycodes/keycodes', () => ({
  serialize: (code: number) => CODES[code] ?? 'KC_NO',
  isMask: () => false,
  findInnerKeycode: () => undefined,
}))

// Layer 0: MO(1), KC_A. Layer 1: KC_1, KC_1. Layer 2: KC_2, KC_2.
function makeKeymap(): Map<string, number> {
  return new Map([['0,0,0', 1], ['0,0,1', 10], ['1,0,0', 11], ['1,0,1', 11], ['2,0,0', 12], ['2,0,1', 12]])
}

const REAL_KEYCODES = new Map([['0,0', 'MO(1)'], ['0,1', 'KC_A']])
const NONE = new Set<string>()

function baseOptions(overrides: Partial<UseLayerHoverPreviewOptions> = {}): UseLayerHoverPreviewOptions {
  return {
    layers: 3,
    currentLayer: 0,
    keymap: makeKeymap(),
    encoderLayout: new Map(),
    encoderCount: 0,
    raw: false,
    disabled: false,
    surfaceKey: 'none',
    deviceKey: 'uid-a',
    realKeycodes: REAL_KEYCODES,
    realRemappedKeys: NONE,
    realEncoderKeycodes: new Map(),
    realRemappedEncoders: NONE,
    ...overrides,
  }
}

function setup(overrides: Partial<UseLayerHoverPreviewOptions> = {}) {
  const opts = baseOptions(overrides)
  const hook = renderHook((props: UseLayerHoverPreviewOptions) => useLayerHoverPreview(props), { initialProps: opts })
  return { ...hook, opts }
}

function dwell(): void {
  act(() => { vi.advanceTimersByTime(SHARED_BUBBLE_OPEN_DELAY_MS) })
}

describe('useLayerHoverPreview — layer panel', () => {
  beforeEach(() => { vi.useFakeTimers() })
  afterEach(() => { vi.useRealTimers() })

  it('shows the hovered layer after the dwell, every key from that layer', () => {
    const { result } = setup()
    act(() => result.current.onLayerHover(2))
    act(() => { vi.advanceTimersByTime(SHARED_BUBBLE_OPEN_DELAY_MS - 1) })
    expect(result.current.previewLayer).toBeNull()
    act(() => { vi.advanceTimersByTime(1) })
    expect(result.current.previewLayer).toBe(2)
    // No key is held back on the real layer for a panel hover.
    expect(result.current.keycodes.get('0,0')).toBe('KC_2')
    expect(result.current.keycodes.get('0,1')).toBe('KC_2')
  })

  it('ignores the current layer and layers the keyboard does not have', () => {
    const { result } = setup()
    for (const layer of [0, 3, -1]) {
      act(() => result.current.onLayerHover(layer))
      dwell()
      expect(result.current.previewLayer).toBeNull()
    }
  })

  it('hovering the current layer hides a visible preview', () => {
    const { result } = setup()
    act(() => result.current.onLayerHover(1))
    dwell()
    expect(result.current.previewLayer).toBe(1)
    act(() => result.current.onLayerHover(0))
    expect(result.current.previewLayer).toBeNull()
  })

  it('does nothing while disabled', () => {
    const { result } = setup({ disabled: true })
    act(() => result.current.onLayerHover(1))
    dwell()
    expect(result.current.previewLayer).toBeNull()
  })

  it('switches to another number right away while a panel preview is visible', () => {
    const { result } = setup()
    act(() => result.current.onLayerHover(1))
    dwell()
    expect(result.current.previewLayer).toBe(1)
    act(() => result.current.onLayerHover(2))
    expect(result.current.previewLayer).toBe(2)
  })

  it('hovering the current layer between two numbers keeps the next switch immediate', () => {
    const { result } = setup()
    act(() => result.current.onLayerHover(1))
    dwell()
    act(() => result.current.onLayerHover(0))
    expect(result.current.previewLayer).toBeNull()
    act(() => result.current.onLayerHover(2))
    expect(result.current.previewLayer).toBe(2)
  })

  it('the immediate switch ends with the hover', () => {
    const { result } = setup()
    act(() => result.current.onLayerHover(1))
    dwell()
    act(() => result.current.onLayerHover(0))
    act(() => result.current.onHoverEnd())
    act(() => result.current.onLayerHover(2))
    expect(result.current.previewLayer).toBeNull()
    dwell()
    expect(result.current.previewLayer).toBe(2)
  })

  it('a hover end and a new number in one batch still wait for the dwell', () => {
    const { result } = setup()
    act(() => result.current.onLayerHover(1))
    dwell()
    act(() => {
      result.current.onHoverEnd()
      result.current.onLayerHover(2)
    })
    expect(result.current.previewLayer).toBeNull()
    dwell()
    expect(result.current.previewLayer).toBe(2)
  })

  it('the immediate switch ends with a key hover', () => {
    const { result } = setup()
    act(() => result.current.onLayerHover(1))
    dwell()
    act(() => result.current.onLayerHover(0))
    // KC_A: not a layer key, so nothing is shown.
    act(() => result.current.onKeyHover({ row: 0, col: 1 } as KleKey))
    act(() => result.current.onLayerHover(2))
    expect(result.current.previewLayer).toBeNull()
    dwell()
    expect(result.current.previewLayer).toBe(2)
  })

  it('the immediate switch ends when the preview is dropped by an edit', () => {
    const { result, rerender, opts } = setup()
    act(() => result.current.onLayerHover(1))
    dwell()
    act(() => result.current.onLayerHover(0))
    rerender({ ...opts, keymap: makeKeymap() })
    act(() => result.current.onLayerHover(2))
    expect(result.current.previewLayer).toBeNull()
    dwell()
    expect(result.current.previewLayer).toBe(2)
  })

  it('waits for the dwell again once the preview has ended', () => {
    const { result } = setup()
    act(() => result.current.onLayerHover(1))
    dwell()
    act(() => result.current.onHoverEnd())
    act(() => result.current.onLayerHover(2))
    expect(result.current.previewLayer).toBeNull()
    dwell()
    expect(result.current.previewLayer).toBe(2)
  })

  it('a visible key preview does not make a panel hover immediate', () => {
    const { result } = setup()
    act(() => result.current.onKeyHover({ row: 0, col: 0 } as KleKey))
    dwell()
    expect(result.current.previewLayer).toBe(1)
    act(() => result.current.onLayerHover(2))
    expect(result.current.previewLayer).toBe(1)
    dwell()
    expect(result.current.previewLayer).toBe(2)
  })

  it('a key hover after a panel preview still waits for the dwell', () => {
    const { result } = setup()
    act(() => result.current.onLayerHover(2))
    dwell()
    act(() => result.current.onKeyHover({ row: 0, col: 0 } as KleKey))
    expect(result.current.previewLayer).toBe(2)
    dwell()
    expect(result.current.previewLayer).toBe(1)
  })

  it('ending the hover hides the preview and cancels a pending one', () => {
    const { result } = setup()
    act(() => result.current.onLayerHover(1))
    dwell()
    act(() => result.current.onHoverEnd())
    expect(result.current.previewLayer).toBeNull()

    act(() => result.current.onLayerHover(1))
    act(() => result.current.onHoverEnd())
    dwell()
    expect(result.current.previewLayer).toBeNull()
  })

  it('a real layer change hides the preview', () => {
    const { result, rerender, opts } = setup()
    act(() => result.current.onLayerHover(1))
    dwell()
    rerender({ ...opts, currentLayer: 1 })
    expect(result.current.previewLayer).toBeNull()
  })

  it('keeps onLayerHover stable across re-renders', () => {
    const { result, rerender, opts } = setup()
    const first = result.current.onLayerHover
    rerender({ ...opts, keymap: new Map(opts.keymap), currentLayer: 1 })
    expect(result.current.onLayerHover).toBe(first)
  })
})
