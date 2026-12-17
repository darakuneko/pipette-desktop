// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

// Layer hover preview timing: the configurable dwell, and switching to the
// previewed layer once its preview has stayed on (auto-switch).

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { renderHook, act } from '@testing-library/react'
import { useLayerHoverPreview, type UseLayerHoverPreviewOptions, type LayerHoverTiming } from '../use-layer-hover-preview'
import { SHARED_BUBBLE_OPEN_DELAY_MS } from '../../../hooks/use-shared-hover-bubble'
import type { KleKey } from '../../../../shared/kle/types'

const CODES: Record<number, string> = {
  1: 'MO(1)',
  2: 'MO(2)',
  10: 'KC_A',
  11: 'KC_1',
  12: 'KC_2',
}

vi.mock('../../../../shared/keycodes/keycodes', () => ({
  serialize: (code: number) => CODES[code] ?? 'KC_NO',
  isMask: () => false,
  findInnerKeycode: () => undefined,
}))

// Layer 0: MO(1), KC_A, MO(2); encoder 0 CW: MO(2). Layers 1 / 2: KC_1 / KC_2.
function makeKeymap(): Map<string, number> {
  return new Map([
    ['0,0,0', 1], ['0,0,1', 10], ['0,0,2', 2],
    ['1,0,0', 11], ['1,0,1', 11], ['1,0,2', 11],
    ['2,0,0', 12], ['2,0,1', 12], ['2,0,2', 12],
  ])
}

const NONE = new Set<string>()
const SWITCH_MS = 1000
const key = (col: number): KleKey => ({ row: 0, col } as KleKey)

// The timing fields are flattened here so each test names only the one it changes.
type Overrides = Partial<UseLayerHoverPreviewOptions> & Partial<LayerHoverTiming>

function baseOptions({
  delayMs = SHARED_BUBBLE_OPEN_DELAY_MS, autoSwitch = true, autoSwitchMs = SWITCH_MS, ...overrides
}: Overrides = {}): UseLayerHoverPreviewOptions {
  return {
    layers: 3,
    currentLayer: 0,
    keymap: makeKeymap(),
    encoderLayout: new Map([['0,0,0', 2]]),
    encoderCount: 1,
    raw: false,
    disabled: false,
    surfaceKey: 'none',
    deviceKey: 'uid-a',
    realKeycodes: new Map([['0,0', 'MO(1)'], ['0,1', 'KC_A'], ['0,2', 'MO(2)']]),
    realRemappedKeys: NONE,
    realEncoderKeycodes: new Map([['0', ['MO(2)', 'KC_NO']]]),
    realRemappedEncoders: NONE,
    timing: { delayMs, autoSwitch, autoSwitchMs },
    onLayerChange: vi.fn(),
    ...overrides,
  }
}

function setup(overrides: Overrides = {}) {
  const opts = baseOptions(overrides)
  const hook = renderHook((props: UseLayerHoverPreviewOptions) => useLayerHoverPreview(props), { initialProps: opts })
  return { ...hook, opts, onLayerChange: opts.onLayerChange as ReturnType<typeof vi.fn> }
}

// One call per timer: the auto-switch timer starts in an effect, after the
// dwell's state update has been committed at the end of `act`.
function advance(ms: number): void {
  act(() => { vi.advanceTimersByTime(ms) })
}

describe('useLayerHoverPreview — dwell setting', () => {
  beforeEach(() => { vi.useFakeTimers() })
  afterEach(() => { vi.useRealTimers() })

  it('waits for delayMs instead of the default', () => {
    const { result } = setup({ delayMs: 1000, autoSwitch: false })
    act(() => result.current.onKeyHover(key(0)))
    advance(999)
    expect(result.current.previewLayer).toBeNull()
    advance(1)
    expect(result.current.previewLayer).toBe(1)
  })

  it('shows on the next tick with a 0 ms dwell', () => {
    const { result } = setup({ delayMs: 0, autoSwitch: false })
    act(() => result.current.onLayerHover(2))
    advance(0)
    expect(result.current.previewLayer).toBe(2)
  })

  it('waits for the default dwell and never switches without timing', () => {
    const { result, onLayerChange } = setup({ timing: undefined })
    act(() => result.current.onKeyHover(key(0)))
    advance(SHARED_BUBBLE_OPEN_DELAY_MS - 1)
    expect(result.current.previewLayer).toBeNull()
    advance(1)
    expect(result.current.previewLayer).toBe(1)
    advance(10 * SWITCH_MS)
    expect(onLayerChange).not.toHaveBeenCalled()
  })

  it('reads a changed dwell without changing the hover callbacks', () => {
    const { result, rerender, opts } = setup({ delayMs: 100 })
    const { onKeyHover, onEncoderHover, onLayerHover, onHoverEnd } = result.current
    rerender({ ...opts, timing: { delayMs: 800, autoSwitch: false, autoSwitchMs: 2000 }, onLayerChange: vi.fn() })
    expect(result.current.onKeyHover).toBe(onKeyHover)
    expect(result.current.onEncoderHover).toBe(onEncoderHover)
    expect(result.current.onLayerHover).toBe(onLayerHover)
    expect(result.current.onHoverEnd).toBe(onHoverEnd)
    act(() => result.current.onKeyHover(key(0)))
    advance(799)
    expect(result.current.previewLayer).toBeNull()
    advance(1)
    expect(result.current.previewLayer).toBe(1)
  })
})

describe('useLayerHoverPreview — auto-switch', () => {
  beforeEach(() => { vi.useFakeTimers() })
  afterEach(() => { vi.useRealTimers() })

  function showKeyPreview(result: { current: ReturnType<typeof useLayerHoverPreview> }): void {
    act(() => result.current.onKeyHover(key(0)))
    advance(SHARED_BUBBLE_OPEN_DELAY_MS)
    expect(result.current.previewLayer).toBe(1)
  }

  it('does nothing while auto-switch is off', () => {
    const { result, onLayerChange } = setup({ autoSwitch: false })
    showKeyPreview(result)
    advance(10 * SWITCH_MS)
    expect(onLayerChange).not.toHaveBeenCalled()
    expect(result.current.previewLayer).toBe(1)
  })

  it('switches to a layer key\'s layer once its preview has stayed on, and drops the preview', () => {
    const { result, onLayerChange } = setup()
    showKeyPreview(result)
    advance(SWITCH_MS - 1)
    expect(onLayerChange).not.toHaveBeenCalled()
    advance(1)
    expect(onLayerChange).toHaveBeenCalledTimes(1)
    expect(onLayerChange).toHaveBeenCalledWith(1)
    expect(result.current.previewLayer).toBeNull()
  })

  it('switches from an encoder direction', () => {
    const { result, onLayerChange } = setup()
    act(() => result.current.onEncoderHover(0, 0))
    advance(SHARED_BUBBLE_OPEN_DELAY_MS)
    advance(SWITCH_MS)
    expect(onLayerChange).toHaveBeenCalledWith(2)
  })

  it('switches from a layer panel number', () => {
    const { result, onLayerChange } = setup()
    act(() => result.current.onLayerHover(2))
    advance(SHARED_BUBBLE_OPEN_DELAY_MS)
    advance(SWITCH_MS)
    expect(onLayerChange).toHaveBeenCalledWith(2)
  })

  it('counts from the start again when the panel moves to another number', () => {
    const { result, onLayerChange } = setup()
    act(() => result.current.onLayerHover(1))
    advance(SHARED_BUBBLE_OPEN_DELAY_MS)
    advance(600)
    act(() => result.current.onLayerHover(2))
    expect(result.current.previewLayer).toBe(2)
    advance(SWITCH_MS - 1)
    expect(onLayerChange).not.toHaveBeenCalled()
    advance(1)
    expect(onLayerChange).toHaveBeenCalledTimes(1)
    expect(onLayerChange).toHaveBeenCalledWith(2)
  })

  it('the next panel number after a switch waits for the dwell, as after a click', () => {
    const { result, rerender, opts, onLayerChange } = setup()
    act(() => result.current.onLayerHover(1))
    advance(SHARED_BUBBLE_OPEN_DELAY_MS)
    advance(SWITCH_MS)
    expect(onLayerChange).toHaveBeenCalledWith(1)
    rerender({ ...opts, currentLayer: 1 })
    act(() => result.current.onLayerHover(2))
    expect(result.current.previewLayer).toBeNull()
    advance(SHARED_BUBBLE_OPEN_DELAY_MS)
    expect(result.current.previewLayer).toBe(2)
  })

  it('ending the hover cancels it', () => {
    const { result, onLayerChange } = setup()
    showKeyPreview(result)
    advance(SWITCH_MS - 1)
    act(() => result.current.onHoverEnd())
    advance(10 * SWITCH_MS)
    expect(onLayerChange).not.toHaveBeenCalled()
  })

  it('a new hover cancels it while the old preview waits on screen', () => {
    const { result, rerender, opts, onLayerChange } = setup()
    rerender({ ...opts, timing: { delayMs: 2 * SWITCH_MS, autoSwitch: true, autoSwitchMs: SWITCH_MS } })
    act(() => result.current.onKeyHover(key(0)))
    advance(2 * SWITCH_MS)
    expect(result.current.previewLayer).toBe(1)
    advance(SWITCH_MS - 1)
    act(() => result.current.onKeyHover(key(2)))
    advance(SWITCH_MS)
    // The old preview is still shown while the new one waits for its dwell.
    expect(result.current.previewLayer).toBe(1)
    expect(onLayerChange).not.toHaveBeenCalled()
    advance(SWITCH_MS)
    expect(result.current.previewLayer).toBe(2)
    advance(SWITCH_MS)
    expect(onLayerChange).toHaveBeenCalledTimes(1)
    expect(onLayerChange).toHaveBeenCalledWith(2)
  })

  it('ending the hover right before the deadline cancels it, before the hide is committed', () => {
    const { result, onLayerChange } = setup()
    showKeyPreview(result)
    advance(SWITCH_MS - 1)
    act(() => {
      result.current.onHoverEnd()
      vi.advanceTimersByTime(1)
    })
    advance(10 * SWITCH_MS)
    expect(onLayerChange).not.toHaveBeenCalled()
    expect(result.current.previewLayer).toBeNull()
  })

  it('a timing change does not bring back a switch a new hover cancelled', () => {
    const { result, rerender, opts, onLayerChange } = setup()
    const slow = { ...opts, timing: { delayMs: 2 * SWITCH_MS, autoSwitch: true, autoSwitchMs: SWITCH_MS } }
    rerender(slow)
    act(() => result.current.onKeyHover(key(0)))
    advance(2 * SWITCH_MS)
    expect(result.current.previewLayer).toBe(1)
    act(() => result.current.onKeyHover(key(2)))
    // A synced settings reload while the old preview waits on screen.
    rerender({ ...slow, timing: { ...slow.timing, autoSwitchMs: SWITCH_MS + 100 } })
    advance(SWITCH_MS + 100)
    expect(result.current.previewLayer).toBe(1)
    expect(onLayerChange).not.toHaveBeenCalled()
    advance(SWITCH_MS - 100)
    expect(result.current.previewLayer).toBe(2)
    advance(SWITCH_MS + 100)
    expect(onLayerChange).toHaveBeenCalledTimes(1)
    expect(onLayerChange).toHaveBeenCalledWith(2)
  })

  it('is cancelled by a device change', () => {
    const { result, rerender, opts, onLayerChange } = setup()
    showKeyPreview(result)
    rerender({ ...opts, deviceKey: 'uid-b' })
    rerender({ ...opts, deviceKey: 'uid-a' })
    advance(10 * SWITCH_MS)
    expect(onLayerChange).not.toHaveBeenCalled()
    expect(result.current.previewLayer).toBeNull()
  })

  it('a hover onto a non-layer key cancels it', () => {
    const { result, onLayerChange } = setup()
    showKeyPreview(result)
    act(() => result.current.onKeyHover(key(1)))
    advance(10 * SWITCH_MS)
    expect(onLayerChange).not.toHaveBeenCalled()
  })

  it('is cancelled when the preview gets blocked', () => {
    const { result, rerender, opts, onLayerChange } = setup()
    showKeyPreview(result)
    rerender({ ...opts, disabled: true })
    rerender({ ...opts, disabled: false })
    advance(10 * SWITCH_MS)
    expect(onLayerChange).not.toHaveBeenCalled()
  })

  it('is cancelled by an edit', () => {
    const { result, rerender, opts, onLayerChange } = setup()
    showKeyPreview(result)
    rerender({ ...opts, keymap: makeKeymap() })
    advance(10 * SWITCH_MS)
    expect(onLayerChange).not.toHaveBeenCalled()
  })

  it('does not switch to a layer the keyboard no longer has', () => {
    const { result, rerender, opts, onLayerChange } = setup()
    act(() => result.current.onLayerHover(2))
    advance(SHARED_BUBBLE_OPEN_DELAY_MS)
    rerender({ ...opts, layers: 2 })
    advance(10 * SWITCH_MS)
    expect(onLayerChange).not.toHaveBeenCalled()
  })

  it('is cancelled on unmount', () => {
    const { result, unmount, onLayerChange } = setup()
    showKeyPreview(result)
    unmount()
    advance(10 * SWITCH_MS)
    expect(onLayerChange).not.toHaveBeenCalled()
  })

  it('keeps the preview when there is nothing to switch with', () => {
    const { result } = setup({ onLayerChange: undefined })
    showKeyPreview(result)
    advance(10 * SWITCH_MS)
    expect(result.current.previewLayer).toBe(1)
  })

  it('calls the latest onLayerChange', () => {
    const { result, rerender, opts, onLayerChange } = setup()
    showKeyPreview(result)
    const latest = vi.fn()
    rerender({ ...opts, onLayerChange: latest })
    advance(SWITCH_MS)
    expect(onLayerChange).not.toHaveBeenCalled()
    expect(latest).toHaveBeenCalledWith(1)
  })
})
