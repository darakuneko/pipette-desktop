// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { describe, it, expect, vi } from 'vitest'
import { render, screen, fireEvent } from '@testing-library/react'
import { KeycodesOverlayPanel } from '../KeycodesOverlayPanel'
import type { LayerPreviewSettings } from '../LayerPreviewSettingsModal'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string) => {
      const map: Record<string, string> = {
        'editorSettings.tabTools': 'Tools',
        'editorSettings.tabLayout': 'Layout',
        'editorSettings.tabSave': 'Save',
        'editorSettings.keyEditorZoom': 'Key Editor Zoom',
        'editor.autoAdvance': 'Auto Move',
        'editorSettings.layerHoverPreview': 'Auto Layer Preview',
        'common.on': 'On',
        'common.off': 'Off',
        'common.edit': 'Edit',
        'editorSettings.layerPreview.enabled': 'Preview on Hover',
        'editorSettings.quickSelect': 'Instant Key Selection',
        'editorSettings.splitKeyMode': 'Separate Shift in Key Picker',
        'editorSettings.entryHoverPreview': 'Fav Hover Details',
        'editor.keyTester.title': 'Key Tester',
        'editor.viewMatrix.label': 'View Matrix',
        'editor.viewMatrix.wires': 'Wires',
        'settings.security': 'Security',
        'security.lock': 'Lock',
        'security.unlock': 'Unlock',
        'security.lockRecConfirmTitle': 'Turn off Record and lock?',
        'security.lockRecConfirmBody': 'Record is on. Locking the keyboard turns Record off.',
        'statusBar.locked': 'Locked',
        'statusBar.unlocked': 'Unlocked',
        'common.cancel': 'Cancel',
      }
      return map[key] ?? key
    },
  }),
}))

function layerPreviewSettings(overrides: Partial<LayerPreviewSettings> = {}): LayerPreviewSettings {
  return {
    enabled: true,
    delayMs: 300,
    autoSwitch: false,
    autoSwitchMs: 1000,
    onEnabledChange: vi.fn(),
    onDelayMsChange: vi.fn(),
    onAutoSwitchChange: vi.fn(),
    onAutoSwitchMsChange: vi.fn(),
    ...overrides,
  }
}

const DEFAULT_PROPS = {
  hasLayoutOptions: false,
  autoAdvance: true,
  onAutoAdvanceChange: vi.fn(),
  matrixMode: false,
  hasMatrixTester: false,
  unlocked: true,
  onLock: vi.fn(),
}

describe('KeycodesOverlayPanel', () => {
  it('renders tools content when no layout options', () => {
    render(<KeycodesOverlayPanel {...DEFAULT_PROPS} />)

    expect(screen.getByTestId('keycodes-overlay-panel')).toBeInTheDocument()
    expect(screen.getByTestId('overlay-auto-advance-row')).toBeInTheDocument()
  })

  it('does not show tabs when no layout options', () => {
    render(<KeycodesOverlayPanel {...DEFAULT_PROPS} />)

    expect(screen.queryByTestId('overlay-tabs')).not.toBeInTheDocument()
  })

  it('shows tabs with proper accessibility when hasLayoutOptions is true', () => {
    render(
      <KeycodesOverlayPanel
        {...DEFAULT_PROPS}
        hasLayoutOptions
        layoutOptions={[{ index: 0, labels: ['Split Backspace'] }]}
        layoutValues={new Map([[0, 0]])}
        onLayoutOptionChange={vi.fn()}
      />,
    )

    const tablist = screen.getByTestId('overlay-tabs')
    expect(tablist).toHaveAttribute('role', 'tablist')

    const layoutTab = screen.getByTestId('overlay-tab-layout')
    expect(layoutTab).toHaveAttribute('role', 'tab')
    expect(layoutTab).toHaveAttribute('aria-selected', 'true')
    expect(layoutTab).toHaveTextContent('Layout')

    const toolsTab = screen.getByTestId('overlay-tab-tools')
    expect(toolsTab).toHaveAttribute('role', 'tab')
    expect(toolsTab).toHaveAttribute('aria-selected', 'false')
    expect(toolsTab).toHaveTextContent('Tools')
  })

  it('defaults to layout tab when hasLayoutOptions is true', () => {
    render(
      <KeycodesOverlayPanel
        {...DEFAULT_PROPS}
        hasLayoutOptions
        layoutOptions={[{ index: 0, labels: ['Split Backspace'] }]}
        layoutValues={new Map([[0, 0]])}
        onLayoutOptionChange={vi.fn()}
      />,
    )

    expect(screen.getByText('Split Backspace')).toBeInTheDocument()
  })

  it('switches to tools tab when clicked', () => {
    render(
      <KeycodesOverlayPanel
        {...DEFAULT_PROPS}
        hasLayoutOptions
        layoutOptions={[{ index: 0, labels: ['Split Backspace'] }]}
        layoutValues={new Map([[0, 0]])}
        onLayoutOptionChange={vi.fn()}
      />,
    )

    fireEvent.click(screen.getByTestId('overlay-tab-tools'))

    expect(screen.getByTestId('overlay-auto-advance-row')).toBeInTheDocument()
    // Layout content is still in DOM (for width stability) but invisible
    expect(screen.getByText('Split Backspace').closest('[inert]')).toBeTruthy()
  })

  it('calls onAutoAdvanceChange when toggle is clicked', () => {
    const onAutoAdvanceChange = vi.fn()
    render(<KeycodesOverlayPanel {...DEFAULT_PROPS} onAutoAdvanceChange={onAutoAdvanceChange} />)

    fireEvent.click(screen.getByTestId('overlay-auto-advance-toggle'))
    expect(onAutoAdvanceChange).toHaveBeenCalledWith(false)
  })

  it('shows lock row with unlocked status', () => {
    render(<KeycodesOverlayPanel {...DEFAULT_PROPS} unlocked />)

    expect(screen.getByTestId('overlay-lock-status')).toHaveTextContent('Unlocked')
  })

  it('hides lock row when isDummy', () => {
    render(<KeycodesOverlayPanel {...DEFAULT_PROPS} isDummy />)

    expect(screen.queryByTestId('overlay-lock-row')).not.toBeInTheDocument()
  })

  it('keeps the Lock button enabled while REC (typingRecordEnabled) is armed, and opens a confirm modal instead of locking directly', () => {
    const onLock = vi.fn()
    render(<KeycodesOverlayPanel {...DEFAULT_PROPS} unlocked typingRecordEnabled onLock={onLock} />)

    const lockButton = screen.getByTestId('overlay-lock-button')
    expect(lockButton).toBeEnabled()

    fireEvent.click(lockButton)

    expect(onLock).not.toHaveBeenCalled()
    expect(screen.getByTestId('lock-rec-confirm-modal')).toBeInTheDocument()
  })

  it('keeps the Lock button enabled when unlocked and REC is off', () => {
    render(<KeycodesOverlayPanel {...DEFAULT_PROPS} unlocked typingRecordEnabled={false} />)

    expect(screen.getByTestId('overlay-lock-button')).toBeEnabled()
  })

  describe('Security row — locked state', () => {
    it('shows an enabled Unlock button when unlockStatusKnown, and clicking it fires onUnlock only', () => {
      const onUnlock = vi.fn()
      const onLock = vi.fn()
      render(
        <KeycodesOverlayPanel
          {...DEFAULT_PROPS}
          unlocked={false}
          unlockStatusKnown
          onUnlock={onUnlock}
          onLock={onLock}
        />,
      )

      const button = screen.getByTestId('overlay-lock-button')
      expect(button).toHaveTextContent('Unlock')
      expect(button).toBeEnabled()

      fireEvent.click(button)

      expect(onUnlock).toHaveBeenCalledTimes(1)
      expect(onLock).not.toHaveBeenCalled()
    })

    it('disables the Unlock button until unlockStatusKnown, and a click fires nothing', () => {
      const onUnlock = vi.fn()
      render(
        <KeycodesOverlayPanel
          {...DEFAULT_PROPS}
          unlocked={false}
          unlockStatusKnown={false}
          onUnlock={onUnlock}
        />,
      )

      const button = screen.getByTestId('overlay-lock-button')
      expect(button).toBeDisabled()

      fireEvent.click(button)

      expect(onUnlock).not.toHaveBeenCalled()
    })
  })

  describe('Security row — unlocked state', () => {
    it('shows a Lock button that calls onLock directly when REC is off, without opening the confirm modal', () => {
      const onLock = vi.fn()
      render(<KeycodesOverlayPanel {...DEFAULT_PROPS} unlocked typingRecordEnabled={false} onLock={onLock} />)

      const button = screen.getByTestId('overlay-lock-button')
      expect(button).toHaveTextContent('Lock')

      fireEvent.click(button)

      expect(onLock).toHaveBeenCalledTimes(1)
      expect(screen.queryByTestId('lock-rec-confirm-modal')).not.toBeInTheDocument()
    })

    it('opens the confirm modal instead of locking when REC is armed, without calling onLock or onTypingRecordDisarm yet', () => {
      const onLock = vi.fn()
      const onTypingRecordDisarm = vi.fn()
      render(
        <KeycodesOverlayPanel
          {...DEFAULT_PROPS}
          unlocked
          typingRecordEnabled
          onLock={onLock}
          onTypingRecordDisarm={onTypingRecordDisarm}
        />,
      )

      expect(screen.queryByTestId('lock-rec-confirm-modal')).not.toBeInTheDocument()

      fireEvent.click(screen.getByTestId('overlay-lock-button'))

      expect(screen.getByTestId('lock-rec-confirm-modal')).toBeInTheDocument()
      expect(onLock).not.toHaveBeenCalled()
      expect(onTypingRecordDisarm).not.toHaveBeenCalled()
    })

    it('confirm flow: closes the modal and calls onTypingRecordDisarm then onLock, each once, in order', () => {
      const calls: string[] = []
      const onLock = vi.fn(() => { calls.push('onLock') })
      const onTypingRecordDisarm = vi.fn(() => { calls.push('onTypingRecordDisarm') })
      render(
        <KeycodesOverlayPanel
          {...DEFAULT_PROPS}
          unlocked
          typingRecordEnabled
          onLock={onLock}
          onTypingRecordDisarm={onTypingRecordDisarm}
        />,
      )

      fireEvent.click(screen.getByTestId('overlay-lock-button'))
      expect(screen.getByTestId('lock-rec-confirm-modal')).toBeInTheDocument()

      fireEvent.click(screen.getByTestId('lock-rec-confirm-confirm'))

      expect(screen.queryByTestId('lock-rec-confirm-modal')).not.toBeInTheDocument()
      expect(onTypingRecordDisarm).toHaveBeenCalledTimes(1)
      expect(onLock).toHaveBeenCalledTimes(1)
      expect(calls).toEqual(['onTypingRecordDisarm', 'onLock'])
    })

    it('cancel flow: clicking Cancel closes the modal without calling onLock or onTypingRecordDisarm', () => {
      const onLock = vi.fn()
      const onTypingRecordDisarm = vi.fn()
      render(
        <KeycodesOverlayPanel
          {...DEFAULT_PROPS}
          unlocked
          typingRecordEnabled
          onLock={onLock}
          onTypingRecordDisarm={onTypingRecordDisarm}
        />,
      )

      fireEvent.click(screen.getByTestId('overlay-lock-button'))
      expect(screen.getByTestId('lock-rec-confirm-modal')).toBeInTheDocument()

      fireEvent.click(screen.getByTestId('lock-rec-confirm-cancel'))

      expect(screen.queryByTestId('lock-rec-confirm-modal')).not.toBeInTheDocument()
      expect(onLock).not.toHaveBeenCalled()
      expect(onTypingRecordDisarm).not.toHaveBeenCalled()
    })

    it('cancel flow: clicking the backdrop closes the modal without calling onLock or onTypingRecordDisarm', () => {
      const onLock = vi.fn()
      const onTypingRecordDisarm = vi.fn()
      render(
        <KeycodesOverlayPanel
          {...DEFAULT_PROPS}
          unlocked
          typingRecordEnabled
          onLock={onLock}
          onTypingRecordDisarm={onTypingRecordDisarm}
        />,
      )

      fireEvent.click(screen.getByTestId('overlay-lock-button'))
      expect(screen.getByTestId('lock-rec-confirm-modal')).toBeInTheDocument()

      fireEvent.click(screen.getByTestId('lock-rec-confirm-backdrop'))

      expect(screen.queryByTestId('lock-rec-confirm-modal')).not.toBeInTheDocument()
      expect(onLock).not.toHaveBeenCalled()
      expect(onTypingRecordDisarm).not.toHaveBeenCalled()
    })
  })

  it('shows matrix tester toggle when hasMatrixTester', () => {
    render(<KeycodesOverlayPanel {...DEFAULT_PROPS} hasMatrixTester onToggleMatrix={vi.fn()} />)

    expect(screen.getByTestId('overlay-matrix-row')).toBeInTheDocument()
  })

  describe('View Matrix card (Wires state + Edit enters the mode)', () => {
    function renderViewMatrix(viewMatrixWires: boolean) {
      const onToggleViewMatrixMode = vi.fn()
      const props = { ...DEFAULT_PROPS, onToggleViewMatrixMode }
      const view = render(<KeycodesOverlayPanel {...props} viewMatrixWires={viewMatrixWires} />)
      const rerenderWires = (next: boolean) => view.rerender(<KeycodesOverlayPanel {...props} viewMatrixWires={next} />)
      return { onToggleViewMatrixMode, rerenderWires }
    }

    it('omits the card without onToggleViewMatrixMode', () => {
      render(<KeycodesOverlayPanel {...DEFAULT_PROPS} />)
      expect(screen.queryByTestId('overlay-view-matrix-row')).not.toBeInTheDocument()
    })

    it('shows the Wires state next to its label, with no switch on the card', () => {
      const { rerenderWires } = renderViewMatrix(false)
      const status = screen.getByTestId('overlay-view-matrix-status')
      expect(status).toHaveTextContent('Off')
      expect(status.className).toContain('text-content-muted')
      rerenderWires(true)
      expect(status).toHaveTextContent('On')
      expect(status.className).toContain('text-accent')
      expect(screen.getByTestId('overlay-view-matrix-edit')).toHaveTextContent('Edit')
      expect(screen.getByTestId('overlay-view-matrix-row').querySelector('[role="switch"]')).toBeNull()
    })

    it('Edit enters the mode directly, with no modal', () => {
      const { onToggleViewMatrixMode } = renderViewMatrix(false)
      fireEvent.click(screen.getByTestId('overlay-view-matrix-edit'))
      expect(onToggleViewMatrixMode).toHaveBeenCalledTimes(1)
      expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
    })
  })

  it('resets to tools tab when hasLayoutOptions becomes false', () => {
    const { rerender } = render(
      <KeycodesOverlayPanel
        {...DEFAULT_PROPS}
        hasLayoutOptions
        layoutOptions={[{ index: 0, labels: ['Split Backspace'] }]}
        layoutValues={new Map([[0, 0]])}
        onLayoutOptionChange={vi.fn()}
      />,
    )

    // Starts on layout tab
    expect(screen.getByText('Split Backspace')).toBeInTheDocument()

    // hasLayoutOptions becomes false
    rerender(<KeycodesOverlayPanel {...DEFAULT_PROPS} />)

    // Should switch to tools tab
    expect(screen.queryByText('Split Backspace')).not.toBeInTheDocument()
    expect(screen.getByTestId('overlay-auto-advance-row')).toBeInTheDocument()
  })

  it('calls onLayoutOptionChange when checkbox toggled', () => {
    const onLayoutOptionChange = vi.fn()
    render(
      <KeycodesOverlayPanel
        {...DEFAULT_PROPS}
        hasLayoutOptions
        layoutOptions={[{ index: 0, labels: ['Split Backspace'] }]}
        layoutValues={new Map([[0, 0]])}
        onLayoutOptionChange={onLayoutOptionChange}
      />,
    )

    const checkbox = screen.getByRole('checkbox')
    fireEvent.click(checkbox)
    expect(onLayoutOptionChange).toHaveBeenCalledWith(0, 1)
  })
})

describe('KeycodesOverlayPanel — Settings / Import layout', () => {
  const ALL_ROWS = {
    ...DEFAULT_PROPS,
    onKeyEditorZoomChange: vi.fn(),
    keyEditorZoom: 100,
    layerPreviewSettings: layerPreviewSettings(),
    quickSelect: false,
    onQuickSelectChange: vi.fn(),
    hasMatrixTester: true,
    onToggleMatrix: vi.fn(),
    onToggleViewMatrixMode: vi.fn(),
    splitKeyMode: 'split' as const,
    onSplitKeyModeChange: vi.fn(),
    onEntryHoverPreviewChange: vi.fn(),
  }

  function rowOrder(container: HTMLElement): string[] {
    return Array.from(container.querySelectorAll('[data-testid$="-row"]'))
      .map((el) => el.getAttribute('data-testid') ?? '')
  }

  it('orders the rows and pairs the half-width toggles', () => {
    const { container } = render(<KeycodesOverlayPanel {...ALL_ROWS} />)
    expect(rowOrder(container)).toEqual([
      'overlay-key-editor-zoom-row',
      'overlay-auto-advance-row',
      'overlay-layer-hover-preview-row',
      'overlay-quick-select-row',
      'overlay-matrix-row',
      'overlay-view-matrix-row',
      'overlay-lock-row',
      'overlay-split-key-mode-row',
      'overlay-entry-hover-preview-row',
    ])
    const first = screen.getByTestId('overlay-auto-advance-row').parentElement!
    expect(screen.getByTestId('overlay-layer-hover-preview-row').parentElement).toBe(first)
    expect(first.className).toContain('grid-cols-2')
    const second = screen.getByTestId('overlay-quick-select-row').parentElement!
    expect(screen.getByTestId('overlay-matrix-row').parentElement).toBe(second)
    expect(second.className).toContain('grid-cols-2')
    const third = screen.getByTestId('overlay-view-matrix-row').parentElement!
    expect(screen.getByTestId('overlay-lock-row').parentElement).toBe(third)
    expect(third.className).toContain('grid-cols-2')
    // Separate Shift and Fav Hover Details each take a full-width row.
    for (const id of ['overlay-split-key-mode-row', 'overlay-entry-hover-preview-row']) {
      expect(screen.getByTestId(id).parentElement?.className).not.toContain('grid-cols-2')
    }
    // Every half-width row lets its labels wrap instead of widening the panel.
    for (const row of [first, second, third]) expect(row.className).toContain('contain-inline-size')
  })

  it('keeps the Security card on one line: the label truncates, the state and button keep their size', () => {
    render(<KeycodesOverlayPanel {...ALL_ROWS} />)
    const row = screen.getByTestId('overlay-lock-row')
    expect(row.className).toContain('min-w-0')
    expect(row.querySelector('span')?.className).toContain('truncate')
    const group = screen.getByTestId('overlay-lock-status').parentElement!
    expect(group).toBe(screen.getByTestId('overlay-lock-button').parentElement)
    expect(group.className).toContain('shrink-0')
  })

  it('keeps Security alone in the left half without View Matrix', () => {
    render(<KeycodesOverlayPanel {...ALL_ROWS} onToggleViewMatrixMode={undefined} />)
    expect(screen.queryByTestId('overlay-view-matrix-row')).not.toBeInTheDocument()
    const row = screen.getByTestId('overlay-lock-row')
    expect(row.parentElement?.className).toContain('grid-cols-2')
    expect(row.parentElement?.children).toHaveLength(1)
  })

  it('keeps View Matrix alone in the left half without Security (dummy definition)', () => {
    render(<KeycodesOverlayPanel {...ALL_ROWS} isDummy />)
    expect(screen.queryByTestId('overlay-lock-row')).not.toBeInTheDocument()
    const row = screen.getByTestId('overlay-view-matrix-row')
    expect(row.parentElement?.className).toContain('grid-cols-2')
    expect(row.parentElement?.children).toHaveLength(1)
  })

  it('renders no empty row when neither View Matrix nor Security applies', () => {
    const { container } = render(<KeycodesOverlayPanel {...ALL_ROWS} onToggleViewMatrixMode={undefined} isDummy />)
    expect(container.querySelectorAll('.grid-cols-2')).toHaveLength(2)
  })

  it('keeps the Auto Layer Preview card on one line: the label truncates, the state and Edit keep their size', () => {
    render(<KeycodesOverlayPanel {...ALL_ROWS} />)
    const row = screen.getByTestId('overlay-layer-hover-preview-row')
    expect(row.className).toContain('min-w-0')
    expect(row.querySelector('span')?.className).toContain('truncate')
    const edit = screen.getByTestId('overlay-layer-hover-preview-edit')
    expect(edit.parentElement?.className).toContain('shrink-0')
    expect(edit.parentElement).toBe(screen.getByTestId('overlay-layer-hover-preview-status').parentElement)
  })

  it('shows the Auto Layer Preview state next to its Edit button', () => {
    const { rerender } = render(<KeycodesOverlayPanel {...DEFAULT_PROPS} layerPreviewSettings={layerPreviewSettings()} />)
    const status = screen.getByTestId('overlay-layer-hover-preview-status')
    expect(status).toHaveTextContent('On')
    expect(status.className).toContain('text-accent')
    rerender(<KeycodesOverlayPanel {...DEFAULT_PROPS} layerPreviewSettings={layerPreviewSettings({ enabled: false })} />)
    expect(status).toHaveTextContent('Off')
    expect(status.className).toContain('text-content-muted')
    // The on/off switch lives in the modal, not on the card.
    expect(screen.queryByRole('switch', { name: 'Auto Layer Preview' })).not.toBeInTheDocument()
  })

  it('opens the settings modal from Edit and closes it', () => {
    const settings = layerPreviewSettings()
    render(<KeycodesOverlayPanel {...DEFAULT_PROPS} layerPreviewSettings={settings} />)
    expect(screen.queryByTestId('layer-preview-settings-modal')).not.toBeInTheDocument()
    fireEvent.click(screen.getByTestId('overlay-layer-hover-preview-edit'))
    expect(screen.getByTestId('layer-preview-settings-modal')).toBeInTheDocument()
    fireEvent.click(screen.getByRole('switch', { name: 'Preview on Hover' }))
    expect(settings.onEnabledChange).toHaveBeenCalledWith(false)
    fireEvent.click(screen.getByTestId('layer-preview-settings-close'))
    expect(screen.queryByTestId('layer-preview-settings-modal')).not.toBeInTheDocument()
  })

  it('omits the Auto Layer Preview card without settings, leaving Auto Move alone in its row', () => {
    render(<KeycodesOverlayPanel {...DEFAULT_PROPS} />)
    expect(screen.queryByTestId('overlay-layer-hover-preview-row')).not.toBeInTheDocument()
    expect(screen.getByTestId('overlay-auto-advance-row').parentElement?.children).toHaveLength(1)
  })

  it('keeps Instant Key Selection alone in the left half when there is no Key Tester', () => {
    render(<KeycodesOverlayPanel {...ALL_ROWS} hasMatrixTester={false} />)
    expect(screen.queryByTestId('overlay-matrix-row')).not.toBeInTheDocument()
    const row = screen.getByTestId('overlay-quick-select-row')
    expect(row.parentElement?.className).toContain('grid-cols-2')
    expect(row.parentElement?.children).toHaveLength(1)
  })

  it('shows Key Tester while it is on even without a tester, and hides it without a toggle handler', () => {
    const { unmount } = render(<KeycodesOverlayPanel {...ALL_ROWS} hasMatrixTester={false} matrixMode />)
    expect(screen.getByTestId('overlay-matrix-row')).toBeInTheDocument()
    unmount()
    render(<KeycodesOverlayPanel {...ALL_ROWS} onToggleMatrix={undefined} />)
    expect(screen.queryByTestId('overlay-matrix-row')).not.toBeInTheDocument()
  })

  it('renders no empty row when neither Instant Key Selection nor Key Tester applies', () => {
    const { container } = render(
      <KeycodesOverlayPanel {...ALL_ROWS} quickSelect={undefined} onQuickSelectChange={undefined} hasMatrixTester={false} />,
    )
    const grids = container.querySelectorAll('.grid-cols-2')
    expect(grids).toHaveLength(2)
    expect(grids[0].contains(screen.getByTestId('overlay-auto-advance-row'))).toBe(true)
    expect(grids[1].contains(screen.getByTestId('overlay-view-matrix-row'))).toBe(true)
  })

  it('shows Fav Hover Details on by default in its own row and flips it', () => {
    const onEntryHoverPreviewChange = vi.fn()
    render(<KeycodesOverlayPanel {...ALL_ROWS} onEntryHoverPreviewChange={onEntryHoverPreviewChange} />)
    const toggle = screen.getByRole('switch', { name: 'Fav Hover Details' })
    expect(toggle).toBe(screen.getByTestId('overlay-entry-hover-preview-toggle'))
    expect(toggle.getAttribute('aria-checked')).toBe('true')
    fireEvent.click(toggle)
    expect(onEntryHoverPreviewChange).toHaveBeenCalledWith(false)
  })

  it('reflects Fav Hover Details off and turns it back on', () => {
    const onEntryHoverPreviewChange = vi.fn()
    render(<KeycodesOverlayPanel {...ALL_ROWS} entryHoverPreview={false} onEntryHoverPreviewChange={onEntryHoverPreviewChange} />)
    const toggle = screen.getByTestId('overlay-entry-hover-preview-toggle')
    expect(toggle.getAttribute('aria-checked')).toBe('false')
    fireEvent.click(toggle)
    expect(onEntryHoverPreviewChange).toHaveBeenCalledWith(true)
  })

  it('keeps the Separate Shift test ids and toggle behavior in its full-width row', () => {
    const onSplitKeyModeChange = vi.fn()
    render(<KeycodesOverlayPanel {...ALL_ROWS} onSplitKeyModeChange={onSplitKeyModeChange} />)
    const toggle = screen.getByTestId('overlay-split-key-mode-toggle')
    expect(screen.getByTestId('overlay-split-key-mode-row').contains(toggle)).toBe(true)
    expect(toggle.getAttribute('aria-checked')).toBe('true')
    fireEvent.click(toggle)
    expect(onSplitKeyModeChange).toHaveBeenCalledWith('flat')
  })

  it('shows Fav Hover Details without Separate Shift', () => {
    render(<KeycodesOverlayPanel {...ALL_ROWS} splitKeyMode={undefined} />)
    expect(screen.queryByTestId('overlay-split-key-mode-row')).not.toBeInTheDocument()
    expect(screen.getByTestId('overlay-entry-hover-preview-row')).toBeInTheDocument()
  })

  it('omits Fav Hover Details without a change handler', () => {
    render(<KeycodesOverlayPanel {...ALL_ROWS} onEntryHoverPreviewChange={undefined} />)
    expect(screen.queryByTestId('overlay-entry-hover-preview-row')).not.toBeInTheDocument()
    expect(screen.getByTestId('overlay-split-key-mode-row')).toBeInTheDocument()
  })
})
