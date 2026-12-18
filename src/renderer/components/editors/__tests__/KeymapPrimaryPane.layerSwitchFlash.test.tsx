// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

// A change of the shown layer lights the editable pane's frame and layer
// label once, through the REAL KeyboardPane / KeyboardWidget tree.

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { render, act, screen } from '@testing-library/react'
import { KeymapPrimaryPane, type KeymapPrimaryPaneProps } from '../KeymapPrimaryPane'
import { KeyboardPane } from '../KeyboardPane'
import { KEY_FLASH_DURATION_MS } from '../../keyboard/key-flash'
import { hoverLayerPanel } from '../layer-panel-hover'
import type { KleKey } from '../../../../shared/kle/types'

vi.mock('../../../../shared/keycodes/keycodes', () => ({
  serialize: () => 'KC_A',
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

const FLASH_TEXT_CLASS = 'layer-switch-flash-text'

function makeKey(col: number): KleKey {
  return {
    x: col, y: 0, width: 1, height: 1, row: 0, col,
    encoderIdx: -1, encoderDir: -1, layoutIndex: -1, layoutOption: -1,
    decal: false, labels: [], x2: 0, y2: 0, width2: 1, height2: 1,
    rotation: 0, rotationX: 0, rotationY: 0, color: '',
    textColor: [], textSize: [], nub: false, stepped: false, ghost: false,
  }
}

// Stable references so a rerender changes only what a test passes.
const KEYS = [makeKey(0), makeKey(1)]
const LABELS = new Map([['0,0', 'KC_A'], ['0,1', 'KC_B']])
const EMPTY_ENCODERS = new Map<string, [string, string]>()
const EMPTY_SET = new Set<string>()
const EMPTY_OPTIONS = new Map<number, number>()
const KEYMAP = new Map<string, number>([['0,0,0', 4], ['0,0,1', 5], ['1,0,0', 4], ['1,0,1', 5]])
const ENCODER_LAYOUT = new Map<string, number>()
const HANDLERS = {
  handleKeyClick: vi.fn(),
  handleKeyDoubleClick: vi.fn(),
  handleEncoderClick: vi.fn(),
  handleEncoderDoubleClick: vi.fn(),
  handleDeselect: vi.fn(),
  handlePackTabChange: vi.fn(),
}
const layerLabel = (n: number): string => `Layer ${n}`

function props(
  { currentLayer = 0, deviceKey = 'uid', ...overrides }: Partial<KeymapPrimaryPaneProps> & { currentLayer?: number; deviceKey?: string } = {},
): KeymapPrimaryPaneProps {
  return {
    showPackTabs: false,
    packTab: 'base',
    keys: KEYS,
    layerKeycodes: LABELS,
    layerEncoderKeycodes: EMPTY_ENCODERS,
    remappedKeys: EMPTY_SET,
    layerEncoderRemapped: EMPTY_SET,
    matrixMode: false,
    pressedKeys: EMPTY_SET,
    everPressedKeys: EMPTY_SET,
    layoutOptions: EMPTY_OPTIONS,
    scale: 1,
    currentLayerLabel: layerLabel(currentLayer),
    primaryKeycodes: LABELS,
    primaryEncoderKeycodes: EMPTY_ENCODERS,
    selectedKey: null,
    selectedEncoder: null,
    selectedMaskPart: false,
    selectedKeycode: null,
    primaryRemappedKeys: EMPTY_SET,
    primaryRemappedEncoders: EMPTY_SET,
    multiSelectedKeys: EMPTY_SET,
    ...HANDLERS,
    layerHoverPreview: {
      layers: 2, currentLayer, keymap: KEYMAP, encoderLayout: ENCODER_LAYOUT, encoderCount: 0,
      layerLabel, deviceKey, blocked: false,
    },
    ...overrides,
  }
}

function frameFlash(): HTMLElement | null {
  return screen.queryByTestId('layer-switch-flash')
}

function label(): HTMLElement {
  return screen.getByTestId('layer-label')
}

function widgetNode(container: HTMLElement): Element {
  const svg = container.querySelector('svg')
  if (!svg) throw new Error('keyboard widget not rendered')
  return svg
}

describe('KeymapPrimaryPane — layer switch flash', () => {
  beforeEach(() => { vi.useFakeTimers() })
  afterEach(() => { vi.useRealTimers() })

  it('does not flash on the first render', () => {
    render(<KeymapPrimaryPane {...props()} />)
    expect(frameFlash()).toBeNull()
    expect(label()).not.toHaveClass(FLASH_TEXT_CLASS)
  })

  it('flashes the frame and the label when the layer changes, keeping the keyboard widget node', () => {
    const { container, rerender } = render(<KeymapPrimaryPane {...props()} />)
    const widget = widgetNode(container)
    rerender(<KeymapPrimaryPane {...props({ currentLayer: 1 })} />)
    const flash = frameFlash()
    expect(flash).not.toBeNull()
    expect(flash).toHaveClass('key-flash-overlay', 'border-accent', 'pointer-events-none')
    expect(label()).toHaveClass(FLASH_TEXT_CLASS)
    expect(label()).toHaveTextContent('Layer 1')
    expect(widgetNode(container)).toBe(widget)
  })

  it('clears the flash after the key-flash duration, so nothing replays later', () => {
    const { rerender } = render(<KeymapPrimaryPane {...props()} />)
    rerender(<KeymapPrimaryPane {...props({ currentLayer: 1 })} />)
    act(() => { vi.advanceTimersByTime(KEY_FLASH_DURATION_MS - 1) })
    expect(frameFlash()).not.toBeNull()
    act(() => { vi.advanceTimersByTime(1) })
    expect(frameFlash()).toBeNull()
    expect(label()).not.toHaveClass(FLASH_TEXT_CLASS)
    expect(vi.getTimerCount()).toBe(0)
  })

  it('restarts on every switch: fresh frame and label nodes, full duration again, same widget node', () => {
    const { container, rerender } = render(<KeymapPrimaryPane {...props()} />)
    const widget = widgetNode(container)
    rerender(<KeymapPrimaryPane {...props({ currentLayer: 1 })} />)
    const firstFrame = frameFlash()
    const firstLabel = label()
    act(() => { vi.advanceTimersByTime(KEY_FLASH_DURATION_MS - 100) })
    rerender(<KeymapPrimaryPane {...props({ currentLayer: 0 })} />)
    expect(frameFlash()).not.toBeNull()
    expect(frameFlash()).not.toBe(firstFrame)
    expect(label()).not.toBe(firstLabel)
    expect(label()).toHaveClass(FLASH_TEXT_CLASS)
    act(() => { vi.advanceTimersByTime(KEY_FLASH_DURATION_MS - 1) })
    expect(frameFlash()).not.toBeNull()
    act(() => { vi.advanceTimersByTime(1) })
    expect(frameFlash()).toBeNull()
    expect(widgetNode(container)).toBe(widget)
  })

  it('does not flash when the keyboard changes, even with a different layer', () => {
    const { rerender } = render(<KeymapPrimaryPane {...props()} />)
    rerender(<KeymapPrimaryPane {...props({ currentLayer: 1, deviceKey: 'other' })} />)
    expect(frameFlash()).toBeNull()
    expect(label()).not.toHaveClass(FLASH_TEXT_CLASS)
  })

  it('a keyboard change stops a flash in progress', () => {
    const { rerender } = render(<KeymapPrimaryPane {...props()} />)
    rerender(<KeymapPrimaryPane {...props({ currentLayer: 1 })} />)
    expect(frameFlash()).not.toBeNull()
    rerender(<KeymapPrimaryPane {...props({ currentLayer: 1, deviceKey: 'other' })} />)
    expect(frameFlash()).toBeNull()
  })

  it('does not replay after a round trip through the simulation tab', () => {
    const tabs = { showPackTabs: true } as const
    const { rerender } = render(<KeymapPrimaryPane {...props({ ...tabs, packTab: 'base' })} />)
    rerender(<KeymapPrimaryPane {...props({ ...tabs, packTab: 'base', currentLayer: 1 })} />)
    act(() => { vi.advanceTimersByTime(KEY_FLASH_DURATION_MS) })
    rerender(<KeymapPrimaryPane {...props({ ...tabs, packTab: 'pack', currentLayer: 1 })} />)
    expect(frameFlash()).toBeNull()
    rerender(<KeymapPrimaryPane {...props({ ...tabs, packTab: 'base', currentLayer: 1 })} />)
    expect(frameFlash()).toBeNull()
    expect(label()).not.toHaveClass(FLASH_TEXT_CLASS)
  })

  it('does not flash on returning to Base after a layer change on the simulation tab', () => {
    const tabs = { showPackTabs: true } as const
    const { rerender } = render(<KeymapPrimaryPane {...props({ ...tabs, packTab: 'pack' })} />)
    rerender(<KeymapPrimaryPane {...props({ ...tabs, packTab: 'pack', currentLayer: 1 })} />)
    act(() => { vi.advanceTimersByTime(100) })
    rerender(<KeymapPrimaryPane {...props({ ...tabs, packTab: 'base', currentLayer: 1 })} />)
    expect(frameFlash()).toBeNull()
    expect(label()).not.toHaveClass(FLASH_TEXT_CLASS)
  })

  it('a quick Base → simulation → Base round trip does not replay a flash in progress', () => {
    const tabs = { showPackTabs: true } as const
    const { rerender } = render(<KeymapPrimaryPane {...props({ ...tabs, packTab: 'base' })} />)
    rerender(<KeymapPrimaryPane {...props({ ...tabs, packTab: 'base', currentLayer: 1 })} />)
    expect(frameFlash()).not.toBeNull()
    act(() => { vi.advanceTimersByTime(100) })
    rerender(<KeymapPrimaryPane {...props({ ...tabs, packTab: 'pack', currentLayer: 1 })} />)
    rerender(<KeymapPrimaryPane {...props({ ...tabs, packTab: 'base', currentLayer: 1 })} />)
    expect(frameFlash()).toBeNull()
    expect(label()).not.toHaveClass(FLASH_TEXT_CLASS)
  })

  it('a preview starting during a flash cancels it on the frame and the label', () => {
    const timing = { delayMs: 100, autoSwitch: false, autoSwitchMs: 0 }
    const withTiming = (currentLayer: number): KeymapPrimaryPaneProps => {
      const p = props({ currentLayer })
      return { ...p, layerHoverPreview: p.layerHoverPreview && { ...p.layerHoverPreview, timing } }
    }
    const { rerender } = render(<KeymapPrimaryPane {...withTiming(0)} />)
    rerender(<KeymapPrimaryPane {...withTiming(1)} />)
    expect(frameFlash()).not.toBeNull()
    act(() => { hoverLayerPanel(0) })
    act(() => { vi.advanceTimersByTime(100) })
    expect(label()).toHaveTextContent('Preview - Layer 0')
    expect(frameFlash()).toBeNull()
    expect(label()).not.toHaveClass(FLASH_TEXT_CLASS)
  })

  it('the simulation pane never flashes, even when the layer changes on it', () => {
    const tabs = { showPackTabs: true, packTab: 'pack' } as const
    const { rerender } = render(<KeymapPrimaryPane {...props(tabs)} />)
    rerender(<KeymapPrimaryPane {...props({ ...tabs, currentLayer: 1 })} />)
    expect(frameFlash()).toBeNull()
    expect(label()).not.toHaveClass(FLASH_TEXT_CLASS)
  })
})

describe('KeyboardPane — layerFlashKey', () => {
  it('renders no flash without the prop', () => {
    render(
      <KeyboardPane
        paneId="primary" isActive keys={KEYS} keycodes={LABELS} encoderKeycodes={EMPTY_ENCODERS}
        selectedKey={null} selectedEncoder={null} selectedMaskPart={false} selectedKeycode={null}
        remappedKeys={EMPTY_SET} layoutOptions={EMPTY_OPTIONS} scale={1}
        layerLabel="Layer 0" layerLabelTestId="layer-label"
      />,
    )
    expect(frameFlash()).toBeNull()
    expect(label()).not.toHaveClass(FLASH_TEXT_CLASS)
  })
})
