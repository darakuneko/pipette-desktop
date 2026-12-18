// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { render, screen, fireEvent, act } from '@testing-library/react'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, opts?: Record<string, unknown>) => {
      const map: Record<string, string> = {
        'common.loading': 'Loading...',
        'editor.keymap.selectKey': 'Click a key to edit',
        'editor.viewMatrix.label': 'View Matrix',
        'keyLabels.qwertyDefaultName': 'QWERTY (Default)',
        'keyLabels.qwertyDefaultShort': 'Default',
      }
      if (key === 'editor.keymap.layer' && opts) return `Layer ${opts.number ?? ''}`
      if (key === 'editor.keymap.layerN' && opts) return `Layer ${opts.n ?? ''}`
      if (key === 'editor.keymap.layerPreview' && opts) return `Preview - ${String(opts.label ?? '')}`
      if (key === 'editorSettings.layerHoverPreview') return 'Auto Layer Preview'
      return map[key] ?? key
    },
  }),
}))

vi.mock('../../../hooks/useAppConfig', () => ({
  useAppConfig: () => ({ config: { maxKeymapHistory: 100 }, loading: false, set: () => {} }),
}))

// A shallow stand-in for the real KeyboardWidget that hands the test its
// key hover callback and shows the label it would draw for key (0,1).
let hoverKey: ((key: KleKey, keycode: string, rect: DOMRect) => void) | undefined
vi.mock('../../keyboard/KeyboardWidget', () => ({
  KeyboardWidget: (props: {
    keycodes: Map<string, string>
    onKeyHover?: (key: KleKey, keycode: string, rect: DOMRect) => void
  }) => {
    hoverKey = props.onKeyHover
    return <div data-testid="keyboard-widget">{props.keycodes.get('0,1')}</div>
  },
}))

// The overlay panel renders beside the picker (`KeymapPickerRegion.tsx`);
// its open button is in the editor's real top-right column
// (`OverlayMenuColumn`, `keymap-editor-toolbar.tsx`).
vi.mock('../../keycodes/TabbedKeycodes', () => ({
  TabbedKeycodes: () => <div data-testid="tabbed-keycodes" />,
}))

vi.mock('../../keycodes/KeyPopover', () => ({
  KeyPopover: () => <div data-testid="key-popover" />,
}))

vi.mock('../../../../shared/keycodes/keycodes', () => ({
  serialize: (code: number) => (code === 0x5221 ? 'MO(1)' : `KC_${code}`),
  deserialize: (val: string) => (val === 'KC_A' ? 4 : 0),
  isMask: () => false,
  isLMKeycode: () => false,
  resolve: () => 0,
  isTapDanceKeycode: () => false,
  getTapDanceIndex: () => -1,
  isMacroKeycode: () => false,
  getMacroIndex: () => -1,
  keycodeLabel: (qmkId: string) => qmkId,
  keycodeTooltip: (qmkId: string) => qmkId,
  isResetKeycode: () => false,
  isModifiableKeycode: () => false,
  extractModMask: () => 0,
  extractBasicKey: (code: number) => code & 0xff,
  buildModMaskKeycode: (mask: number, key: number) => (mask << 8) | key,
  findKeycode: (qmkId: string) => ({ qmkId, label: qmkId }),
  findInnerKeycode: () => undefined,
}))

vi.mock('../../keycodes/ModifierCheckboxStrip', () => ({
  ModifierCheckboxStrip: () => null,
}))

vi.mock('../../../../shared/macro', () => ({
  deserializeAllMacros: () => [],
}))

vi.mock('../TapDanceModal', () => ({ TapDanceModal: () => null }))
vi.mock('../MacroModal', () => ({ MacroModal: () => null }))

import { KeymapEditor } from './keymap-editor-harness'
import type { LayerPreviewSettings } from '../LayerPreviewSettingsModal'
import { SHARED_BUBBLE_OPEN_DELAY_MS } from '../../../hooks/use-shared-hover-bubble'
import type { KleKey } from '../../../../shared/kle/types'

const KEY_DEFAULTS: KleKey = {
  x: 0, y: 0, width: 1, height: 1, row: 0, col: 0,
  encoderIdx: -1, encoderDir: -1, layoutIndex: -1, layoutOption: -1,
  decal: false, labels: [], x2: 0, y2: 0, width2: 1, height2: 1,
  rotation: 0, rotationX: 0, rotationY: 0, color: '',
  textColor: [], textSize: [], nub: false, stepped: false, ghost: false,
}

const makeKey = (x: number, col: number): KleKey => ({ ...KEY_DEFAULTS, x, col })
const LAYOUT = { keys: [makeKey(0, 0), makeKey(1, 1)] }
// Layer 0: MO(1), KC_5. Layer 1: KC_7, KC_8.
const KEYMAP = new Map([['0,0,0', 0x5221], ['0,0,1', 5], ['1,0,0', 7], ['1,0,1', 8]])
const ENCODERS = new Map<string, number>()

function defaultProps(overrides: Record<string, unknown> = {}) {
  return {
    layout: LAYOUT,
    layers: 2,
    currentLayer: 0,
    onLayerChange: vi.fn(),
    keymap: KEYMAP,
    encoderLayout: ENCODERS,
    encoderCount: 0,
    layoutOptions: new Map<number, number>(),
    onSetKey: vi.fn().mockResolvedValue(undefined),
    onSetKeysBulk: vi.fn().mockResolvedValue(undefined),
    onSetEncoder: vi.fn().mockResolvedValue(undefined),
    rows: 1,
    cols: 2,
    ...overrides,
  }
}

function hoverLayerKeyAndDwell(): void {
  act(() => hoverKey?.(makeKey(0, 0), 'MO(1)', new DOMRect()))
  act(() => { vi.advanceTimersByTime(SHARED_BUBBLE_OPEN_DELAY_MS) })
}

describe('KeymapEditor — Auto Layer Preview setting', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    vi.useFakeTimers()
  })
  afterEach(() => { vi.useRealTimers() })

  it('previews by default when the setting is omitted', () => {
    render(<KeymapEditor {...defaultProps()} />)
    hoverLayerKeyAndDwell()
    expect(screen.getByTestId('layer-label')).toHaveTextContent('Preview - Layer 1')
    expect(screen.getByTestId('keyboard-widget')).toHaveTextContent('KC_8')
  })

  it('does not preview when the setting is off', () => {
    render(<KeymapEditor {...defaultProps({ layerPreviewSettings: previewSettings({ enabled: false }) })} />)
    hoverLayerKeyAndDwell()
    expect(screen.getByTestId('layer-label')).toHaveTextContent('Layer 0')
    expect(screen.getByTestId('keyboard-widget')).toHaveTextContent('KC_5')
  })

  it('turning it off hides a visible preview, which does not come back when turned on again', () => {
    const { rerender } = render(<KeymapEditor {...defaultProps({ layerPreviewSettings: previewSettings() })} />)
    hoverLayerKeyAndDwell()
    expect(screen.getByTestId('layer-label')).toHaveTextContent('Preview - Layer 1')

    rerender(<KeymapEditor {...defaultProps({ layerPreviewSettings: previewSettings({ enabled: false }) })} />)
    expect(screen.getByTestId('layer-label')).toHaveTextContent('Layer 0')
    rerender(<KeymapEditor {...defaultProps({ layerPreviewSettings: previewSettings() })} />)
    act(() => { vi.advanceTimersByTime(SHARED_BUBBLE_OPEN_DELAY_MS) })
    expect(screen.getByTestId('layer-label')).toHaveTextContent('Layer 0')
  })

  it('turning it off cancels a pending preview', () => {
    const { rerender } = render(<KeymapEditor {...defaultProps({ layerPreviewSettings: previewSettings() })} />)
    act(() => hoverKey?.(makeKey(0, 0), 'MO(1)', new DOMRect()))
    rerender(<KeymapEditor {...defaultProps({ layerPreviewSettings: previewSettings({ enabled: false }) })} />)
    rerender(<KeymapEditor {...defaultProps({ layerPreviewSettings: previewSettings() })} />)
    act(() => { vi.advanceTimersByTime(SHARED_BUBBLE_OPEN_DELAY_MS) })
    expect(screen.getByTestId('layer-label')).toHaveTextContent('Layer 0')
  })

  it('shows the setting in the Settings / Import tab and reports changes from its modal', () => {
    const settings = previewSettings({ enabled: false })
    render(<KeymapEditor {...defaultProps({ layerPreviewSettings: settings })} />)
    expect(screen.getByTestId('overlay-layer-hover-preview-status')).toHaveTextContent('common.off')
    fireEvent.click(screen.getByTestId('overlay-layer-hover-preview-edit'))
    const toggle = screen.getByTestId('layer-preview-enabled-toggle')
    expect(toggle).toHaveAttribute('aria-checked', 'false')
    fireEvent.click(toggle)
    expect(settings.onEnabledChange).toHaveBeenCalledWith(true)
  })

  it('leaves the settings panel open behind the modal on clicks and Escape', () => {
    render(<KeymapEditor {...defaultProps({ layerPreviewSettings: previewSettings() })} />)
    const panelButton = screen.getByRole('button', { name: 'editorSettings.title' })
    fireEvent.click(panelButton)
    expect(panelButton).toHaveAttribute('aria-expanded', 'true')
    fireEvent.click(screen.getByTestId('overlay-layer-hover-preview-edit'))
    const modal = screen.getByTestId('layer-preview-settings-modal')
    fireEvent.mouseDown(modal)
    fireEvent.click(modal)
    expect(panelButton).toHaveAttribute('aria-expanded', 'true')
    fireEvent.keyDown(document.body, { key: 'Escape' })
    expect(screen.queryByTestId('layer-preview-settings-modal')).not.toBeInTheDocument()
    expect(panelButton).toHaveAttribute('aria-expanded', 'true')
    // With the modal closed, an outside click closes the panel again.
    fireEvent.mouseDown(document.body)
    expect(panelButton).toHaveAttribute('aria-expanded', 'false')
  })

  it('closes the settings panel on an outside click or Escape while no dialog is open', () => {
    render(<KeymapEditor {...defaultProps({ layerPreviewSettings: previewSettings() })} />)
    const panelButton = screen.getByRole('button', { name: 'editorSettings.title' })
    fireEvent.click(panelButton)
    expect(panelButton).toHaveAttribute('aria-expanded', 'true')
    fireEvent.mouseDown(document.body)
    expect(panelButton).toHaveAttribute('aria-expanded', 'false')
    fireEvent.click(panelButton)
    expect(panelButton).toHaveAttribute('aria-expanded', 'true')
    fireEvent.keyDown(document.body, { key: 'Escape' })
    expect(panelButton).toHaveAttribute('aria-expanded', 'false')
  })

  it('waits for the set delay before previewing', () => {
    render(<KeymapEditor {...defaultProps({ layerPreviewSettings: previewSettings({ delayMs: 1000 }) })} />)
    act(() => hoverKey?.(makeKey(0, 0), 'MO(1)', new DOMRect()))
    act(() => { vi.advanceTimersByTime(999) })
    expect(screen.getByTestId('layer-label')).toHaveTextContent('Layer 0')
    act(() => { vi.advanceTimersByTime(1) })
    expect(screen.getByTestId('layer-label')).toHaveTextContent('Preview - Layer 1')
  })

  it('switches to the previewed layer once the preview has stayed on, with auto-switch on', () => {
    const onLayerChange = vi.fn()
    render(<KeymapEditor {...defaultProps({ onLayerChange, layerPreviewSettings: previewSettings({ autoSwitch: true, autoSwitchMs: 500 }) })} />)
    hoverLayerKeyAndDwell()
    act(() => { vi.advanceTimersByTime(499) })
    expect(onLayerChange).not.toHaveBeenCalled()
    act(() => { vi.advanceTimersByTime(1) })
    expect(onLayerChange).toHaveBeenCalledWith(1)
  })

  it('does not switch with auto-switch off', () => {
    const onLayerChange = vi.fn()
    render(<KeymapEditor {...defaultProps({ onLayerChange, layerPreviewSettings: previewSettings({ autoSwitchMs: 500 }) })} />)
    hoverLayerKeyAndDwell()
    act(() => { vi.advanceTimersByTime(5000) })
    expect(onLayerChange).not.toHaveBeenCalled()
  })
})

function previewSettings(overrides: Partial<LayerPreviewSettings> = {}): LayerPreviewSettings {
  return {
    enabled: true,
    delayMs: SHARED_BUBBLE_OPEN_DELAY_MS,
    autoSwitch: false,
    autoSwitchMs: 1000,
    onEnabledChange: vi.fn(),
    onDelayMsChange: vi.fn(),
    onAutoSwitchChange: vi.fn(),
    onAutoSwitchMsChange: vi.fn(),
    ...overrides,
  }
}

describe('KeymapEditor — layer panel hover preview', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    vi.useFakeTimers()
  })
  afterEach(() => { vi.useRealTimers() })

  function hoverPanelNumber(layer: number): void {
    fireEvent.mouseEnter(screen.getByTestId(`layer-panel-layer-num-${layer}`))
  }

  function panelListArea(): HTMLElement {
    const parent = screen.getByTestId('layer-panel-layer-0').parentElement
    if (!parent) throw new Error('no list area')
    return parent
  }

  it('hovering a number previews that layer, and leaving the list restores the real one', () => {
    render(<KeymapEditor {...defaultProps()} />)
    hoverPanelNumber(1)
    expect(screen.getByTestId('layer-label')).toHaveTextContent('Layer 0')
    act(() => { vi.advanceTimersByTime(SHARED_BUBBLE_OPEN_DELAY_MS) })
    expect(screen.getByTestId('layer-label')).toHaveTextContent('Preview - Layer 1')
    expect(screen.getByTestId('keyboard-widget')).toHaveTextContent('KC_8')

    fireEvent.mouseLeave(panelListArea())
    expect(screen.getByTestId('layer-label')).toHaveTextContent('Layer 0')
    expect(screen.getByTestId('keyboard-widget')).toHaveTextContent('KC_5')
  })

  it('does not preview when the setting is off', () => {
    render(<KeymapEditor {...defaultProps({ layerPreviewSettings: previewSettings({ enabled: false }) })} />)
    hoverPanelNumber(1)
    act(() => { vi.advanceTimersByTime(SHARED_BUBBLE_OPEN_DELAY_MS) })
    expect(screen.getByTestId('layer-label')).toHaveTextContent('Layer 0')
  })

  it('switches to a hovered number\'s layer once the preview has stayed on, with auto-switch on', () => {
    const onLayerChange = vi.fn()
    render(<KeymapEditor {...defaultProps({ onLayerChange, layerPreviewSettings: previewSettings({ autoSwitch: true, autoSwitchMs: 500 }) })} />)
    hoverPanelNumber(1)
    act(() => { vi.advanceTimersByTime(SHARED_BUBBLE_OPEN_DELAY_MS) })
    act(() => { vi.advanceTimersByTime(500) })
    expect(onLayerChange).toHaveBeenCalledWith(1)
  })

  it('clicking the number switches layers and the preview goes with the real layer change', () => {
    const onLayerChange = vi.fn()
    const { rerender } = render(<KeymapEditor {...defaultProps({ onLayerChange })} />)
    hoverPanelNumber(1)
    act(() => { vi.advanceTimersByTime(SHARED_BUBBLE_OPEN_DELAY_MS) })
    fireEvent.click(screen.getByTestId('layer-panel-layer-num-1'))
    expect(onLayerChange).toHaveBeenCalledWith(1)
    rerender(<KeymapEditor {...defaultProps({ onLayerChange, currentLayer: 1 })} />)
    expect(screen.getByTestId('layer-label')).toHaveTextContent('Layer 1')
    expect(screen.getByTestId('layer-label')).not.toHaveTextContent('Preview')
  })
})

describe('KeymapEditor — layer switch flash', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    vi.useFakeTimers()
  })
  afterEach(() => { vi.useRealTimers() })

  it('lights the frame and the layer label when a layer number is clicked', () => {
    const onLayerChange = vi.fn()
    const { rerender } = render(<KeymapEditor {...defaultProps({ onLayerChange })} />)
    expect(screen.queryByTestId('layer-switch-flash')).toBeNull()
    fireEvent.click(screen.getByTestId('layer-panel-layer-num-1'))
    expect(onLayerChange).toHaveBeenCalledWith(1)
    rerender(<KeymapEditor {...defaultProps({ onLayerChange, currentLayer: 1 })} />)
    expect(screen.getByTestId('layer-switch-flash')).toBeInTheDocument()
    expect(screen.getByTestId('layer-label')).toHaveClass('layer-switch-flash-text')
  })

  it('lights them when Auto Layer Preview switches the layer', () => {
    const onLayerChange = vi.fn()
    const settings = previewSettings({ autoSwitch: true, autoSwitchMs: 500 })
    const { rerender } = render(<KeymapEditor {...defaultProps({ onLayerChange, layerPreviewSettings: settings })} />)
    hoverLayerKeyAndDwell()
    act(() => { vi.advanceTimersByTime(500) })
    expect(onLayerChange).toHaveBeenCalledWith(1)
    expect(screen.queryByTestId('layer-switch-flash')).toBeNull()
    rerender(<KeymapEditor {...defaultProps({ onLayerChange, layerPreviewSettings: settings, currentLayer: 1 })} />)
    expect(screen.getByTestId('layer-switch-flash')).toBeInTheDocument()
    expect(screen.getByTestId('layer-label')).toHaveTextContent('Layer 1')
    expect(screen.getByTestId('layer-label')).not.toHaveTextContent('Preview')
  })
})
