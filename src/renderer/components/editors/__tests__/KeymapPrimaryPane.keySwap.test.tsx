// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

// Drag to swap wired through the REAL KeyboardPane / KeyboardWidget tree:
// only the editable pane takes it, a press drops the layer hover preview,
// and no preview (key, encoder or layer panel) starts while dragging.

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { render, fireEvent, act, screen } from '@testing-library/react'
import { KeymapPrimaryPane, type KeymapPrimaryPaneProps } from '../KeymapPrimaryPane'
import { hoverLayerPanel } from '../layer-panel-hover'
import { SHARED_BUBBLE_OPEN_DELAY_MS } from '../../../hooks/use-shared-hover-bubble'
import type { KleKey } from '../../../../shared/kle/types'

const CODES: Record<number, string> = { 1: 'MO(1)', 10: 'KC_A', 11: 'KC_1', 12: 'KC_2' }

vi.mock('../../../../shared/keycodes/keycodes', () => ({
  serialize: (code: number) => CODES[code] ?? 'KC_NO',
  keycodeLabel: (kc: string) => kc,
  isMask: () => false,
  findOuterKeycode: () => undefined,
  findInnerKeycode: () => undefined,
}))

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, opts?: Record<string, unknown>) =>
      key === 'editor.keymap.layerPreview' ? `Preview - ${String(opts?.label ?? '')}` : key,
  }),
}))

vi.mock('../KeymapPackTabs', () => ({
  KeymapPackTabs: () => <div data-testid="pack-tabs" />,
  KeymapPackApplyButton: () => null,
}))

function makeKey(col: number): KleKey {
  return {
    x: col, y: 0, width: 1, height: 1, row: 0, col,
    encoderIdx: -1, encoderDir: -1, layoutIndex: -1, layoutOption: -1,
    decal: false, labels: [], x2: 0, y2: 0, width2: 1, height2: 1,
    rotation: 0, rotationX: 0, rotationY: 0, color: '',
    textColor: [], textSize: [], nub: false, stepped: false, ghost: false,
  }
}

// Layer 0: MO(1), KC_A. Layer 1: KC_1, KC_2.
const KEYMAP = new Map<string, number>([['0,0,0', 1], ['0,0,1', 10], ['1,0,0', 11], ['1,0,1', 12]])
const LABELS: [string, string][] = [['0,0', 'MO(1)'], ['0,1', 'KC_A']]

function baseProps(overrides: Partial<KeymapPrimaryPaneProps> = {}): KeymapPrimaryPaneProps {
  return {
    showPackTabs: false,
    packTab: 'pack',
    keys: [makeKey(0), makeKey(1)],
    layerKeycodes: new Map(LABELS),
    layerEncoderKeycodes: new Map(),
    remappedKeys: new Set(),
    layerEncoderRemapped: new Set(),
    matrixMode: false,
    pressedKeys: new Set(),
    everPressedKeys: new Set(),
    layoutOptions: new Map(),
    scale: 1,
    currentLayerLabel: 'Layer 0',
    primaryKeycodes: new Map(LABELS),
    primaryEncoderKeycodes: new Map(),
    selectedKey: null,
    selectedEncoder: null,
    selectedMaskPart: false,
    selectedKeycode: null,
    primaryRemappedKeys: new Set(),
    primaryRemappedEncoders: new Set(),
    multiSelectedKeys: new Set(),
    handleKeyClick: vi.fn(),
    handleKeyDoubleClick: vi.fn(),
    handleEncoderClick: vi.fn(),
    handleEncoderDoubleClick: vi.fn(),
    handleDeselect: vi.fn(),
    handlePackTabChange: vi.fn(),
    layerHoverPreview: {
      layers: 2, currentLayer: 0, keymap: KEYMAP, encoderLayout: new Map(), encoderCount: 0,
      layerLabel: (n: number) => (n === 1 ? 'Nav' : `Layer ${n}`), deviceKey: 'uid', blocked: false,
    },
    ...overrides,
  }
}

function keyGroup(container: HTMLElement, col: number): Element {
  const g = container.querySelector(`[data-key-pos="0,${col}"]`)
  if (!g) throw new Error(`key 0,${col} not rendered`)
  return g
}

const footer = (): string | null => screen.getByTestId('layer-label').textContent
const dwell = (): void => { act(() => { vi.advanceTimersByTime(SHARED_BUBBLE_OPEN_DELAY_MS) }) }

let underPointer: Element | null = null

function startDrag(container: HTMLElement): void {
  fireEvent.pointerDown(keyGroup(container, 1), { button: 0, pointerId: 1, clientX: 0, clientY: 0 })
  underPointer = keyGroup(container, 0)
  fireEvent.pointerMove(window, { pointerId: 1, clientX: 20, clientY: 0 })
}

describe('KeymapPrimaryPane — drag to swap', () => {
  beforeEach(() => {
    vi.useFakeTimers()
    underPointer = null
    Object.defineProperty(document, 'elementFromPoint', { configurable: true, value: () => underPointer })
  })
  afterEach(() => {
    vi.useRealTimers()
    delete (document as { elementFromPoint?: unknown }).elementFromPoint
  })

  it('reports the press (before the drag threshold) and the swap from the editable pane', () => {
    const keySwap = { onPress: vi.fn(), onSwap: vi.fn() }
    const { container } = render(<KeymapPrimaryPane {...baseProps({ keySwap })} />)
    fireEvent.pointerDown(keyGroup(container, 1), { button: 0, pointerId: 1, clientX: 0, clientY: 0 })
    // The layer the swap writes to is fixed here, so a layer change (an
    // auto-switching preview) before the drag starts aborts the drop.
    expect(keySwap.onPress).toHaveBeenCalledTimes(1)
    underPointer = keyGroup(container, 0)
    fireEvent.pointerMove(window, { pointerId: 1, clientX: 20, clientY: 0 })
    expect(keySwap.onPress).toHaveBeenCalledTimes(1)
    fireEvent.pointerUp(window, { button: 0, pointerId: 1, clientX: 20, clientY: 0 })
    expect(keySwap.onSwap).toHaveBeenCalledWith({ kind: 'key', row: 0, col: 1 }, { kind: 'key', row: 0, col: 0 })
  })

  it('the simulation (pack) pane never takes it', () => {
    const keySwap = { onPress: vi.fn(), onSwap: vi.fn() }
    const { container } = render(<KeymapPrimaryPane {...baseProps({ keySwap, showPackTabs: true, packTab: 'pack' })} />)
    startDrag(container)
    fireEvent.pointerUp(window, { button: 0, pointerId: 1, clientX: 20, clientY: 0 })
    expect(keySwap.onPress).not.toHaveBeenCalled()
    expect(keySwap.onSwap).not.toHaveBeenCalled()
  })

  it('a press drops a visible layer preview', () => {
    const keySwap = { onPress: vi.fn(), onSwap: vi.fn() }
    const { container } = render(<KeymapPrimaryPane {...baseProps({ keySwap })} />)
    fireEvent.mouseEnter(keyGroup(container, 0))
    dwell()
    expect(footer()).toBe('Preview - Nav')
    fireEvent.pointerDown(keyGroup(container, 0), { button: 0, pointerId: 1, clientX: 0, clientY: 0 })
    expect(footer()).toBe('Layer 0')
  })

  it('no key or layer-panel preview starts while dragging, and hovers work again after the drop', () => {
    const keySwap = { onPress: vi.fn(), onSwap: vi.fn() }
    const { container } = render(<KeymapPrimaryPane {...baseProps({ keySwap })} />)
    startDrag(container)
    fireEvent.mouseEnter(keyGroup(container, 0))
    dwell()
    expect(footer()).toBe('Layer 0')
    act(() => { hoverLayerPanel(1) })
    dwell()
    expect(footer()).toBe('Layer 0')
    fireEvent.pointerUp(window, { button: 0, pointerId: 1, clientX: 20, clientY: 0 })
    fireEvent.mouseEnter(keyGroup(container, 0))
    dwell()
    expect(footer()).toBe('Preview - Nav')
  })
})
