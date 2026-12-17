// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { describe, it, expect, vi } from 'vitest'
import { render, screen, fireEvent } from '@testing-library/react'
import { LayerPreviewSettingsModal, type LayerPreviewSettings } from '../LayerPreviewSettingsModal'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string) => {
      const map: Record<string, string> = {
        'editorSettings.layerHoverPreview': 'Auto Layer Preview',
        'editorSettings.layerPreview.enabled': 'Preview on Hover',
        'editorSettings.layerPreview.delay': 'Delay Before Preview',
        'editorSettings.layerPreview.autoSwitch': 'Switch to Previewed Layer',
        'editorSettings.layerPreview.autoSwitchDelay': 'Time Before Switching',
        'common.close': 'Close',
      }
      return map[key] ?? key
    },
  }),
}))

function makeSettings(overrides: Partial<LayerPreviewSettings> = {}): LayerPreviewSettings {
  return {
    enabled: true,
    delayMs: 300,
    autoSwitch: true,
    autoSwitchMs: 1000,
    onEnabledChange: vi.fn(),
    onDelayMsChange: vi.fn(),
    onAutoSwitchChange: vi.fn(),
    onAutoSwitchMsChange: vi.fn(),
    ...overrides,
  }
}

function renderModal(settings = makeSettings(), onClose = vi.fn()) {
  render(<LayerPreviewSettingsModal open onClose={onClose} settings={settings} />)
  return { settings, onClose }
}

const delayInput = () => screen.getByTestId('layer-preview-delay-input') as HTMLInputElement
const switchMsInput = () => screen.getByTestId('layer-preview-auto-switch-delay-input') as HTMLInputElement

describe('LayerPreviewSettingsModal', () => {
  it('renders nothing while closed', () => {
    render(<LayerPreviewSettingsModal open={false} onClose={vi.fn()} settings={makeSettings()} />)
    expect(screen.queryByTestId('layer-preview-settings-modal')).not.toBeInTheDocument()
  })

  it('is a titled dialog in the document body', () => {
    renderModal()
    const dialog = screen.getByRole('dialog', { name: 'Auto Layer Preview' })
    expect(dialog.getAttribute('aria-modal')).toBe('true')
    expect(dialog.className).toContain('rounded-2xl')
    expect(screen.getByTestId('layer-preview-settings-backdrop').parentElement).toBe(document.body)
  })

  it('shows the current values', () => {
    renderModal()
    expect(screen.getByRole('switch', { name: 'Preview on Hover' })).toHaveAttribute('aria-checked', 'true')
    expect(screen.getByRole('switch', { name: 'Switch to Previewed Layer' })).toHaveAttribute('aria-checked', 'true')
    expect(delayInput().value).toBe('300')
    expect(switchMsInput().value).toBe('1000')
  })

  it('flips the two switches', () => {
    const { settings } = renderModal()
    fireEvent.click(screen.getByRole('switch', { name: 'Preview on Hover' }))
    expect(settings.onEnabledChange).toHaveBeenCalledWith(false)
    fireEvent.click(screen.getByRole('switch', { name: 'Switch to Previewed Layer' }))
    expect(settings.onAutoSwitchChange).toHaveBeenCalledWith(false)
  })

  it('disables the other three controls while the preview is off', () => {
    renderModal(makeSettings({ enabled: false }))
    expect(screen.getByRole('switch', { name: 'Preview on Hover' })).not.toBeDisabled()
    expect(delayInput()).toBeDisabled()
    expect(screen.getByRole('switch', { name: 'Switch to Previewed Layer' })).toBeDisabled()
    expect(switchMsInput()).toBeDisabled()
  })

  it('disables only the switch time while auto-switch is off', () => {
    renderModal(makeSettings({ autoSwitch: false }))
    expect(delayInput()).not.toBeDisabled()
    expect(screen.getByRole('switch', { name: 'Switch to Previewed Layer' })).not.toBeDisabled()
    expect(switchMsInput()).toBeDisabled()
  })

  it('does not save while typing, and saves on blur', () => {
    const { settings } = renderModal()
    fireEvent.change(delayInput(), { target: { value: '45' } })
    fireEvent.change(delayInput(), { target: { value: '450' } })
    expect(settings.onDelayMsChange).not.toHaveBeenCalled()
    expect(delayInput().value).toBe('450')
    fireEvent.blur(delayInput())
    expect(settings.onDelayMsChange).toHaveBeenCalledTimes(1)
    expect(settings.onDelayMsChange).toHaveBeenCalledWith(450)
  })

  it('keeps a value typed digit by digit intact until blur', () => {
    // 299 is one below the saved 300 on the way to 2999.
    const { settings } = renderModal(makeSettings({ autoSwitchMs: 300 }))
    fireEvent.change(switchMsInput(), { target: { value: '' } })
    // Each keystroke appends to what the input shows, as typing does.
    for (const digit of '2999') {
      fireEvent.change(switchMsInput(), { target: { value: switchMsInput().value + digit } })
    }
    expect(settings.onAutoSwitchMsChange).not.toHaveBeenCalled()
    expect(switchMsInput().value).toBe('2999')
    fireEvent.blur(switchMsInput())
    expect(settings.onAutoSwitchMsChange).toHaveBeenCalledTimes(1)
    expect(settings.onAutoSwitchMsChange).toHaveBeenCalledWith(2999)
  })

  it('steps both inputs by 50 ms', () => {
    renderModal()
    expect(delayInput().step).toBe('50')
    expect(switchMsInput().step).toBe('50')
  })

  it('clamps a value out of range on blur', () => {
    const { settings } = renderModal()
    fireEvent.change(switchMsInput(), { target: { value: '30' } })
    expect(settings.onAutoSwitchMsChange).not.toHaveBeenCalled()
    fireEvent.blur(switchMsInput())
    expect(settings.onAutoSwitchMsChange).toHaveBeenCalledWith(300)
    expect(switchMsInput().value).toBe('300')
  })

  it('clamps on Enter', () => {
    const { settings } = renderModal()
    fireEvent.change(delayInput(), { target: { value: '5000' } })
    fireEvent.keyDown(delayInput(), { key: 'Enter' })
    expect(settings.onDelayMsChange).toHaveBeenCalledWith(2000)
    expect(delayInput().value).toBe('2000')
  })

  it('restores the saved value for an empty entry', () => {
    const { settings } = renderModal()
    fireEvent.change(delayInput(), { target: { value: '' } })
    fireEvent.blur(delayInput())
    expect(settings.onDelayMsChange).not.toHaveBeenCalled()
    expect(delayInput().value).toBe('300')
  })

  it('closes from the close button, Escape and the backdrop, but not from a click inside', () => {
    const onClose = vi.fn()
    const outer = vi.fn()
    render(
      <div onClick={outer}>
        <LayerPreviewSettingsModal open onClose={onClose} settings={makeSettings()} />
      </div>,
    )
    fireEvent.click(screen.getByTestId('layer-preview-settings-modal'))
    expect(onClose).not.toHaveBeenCalled()
    fireEvent.click(screen.getByTestId('layer-preview-settings-close'))
    expect(onClose).toHaveBeenCalledTimes(1)
    fireEvent.keyDown(window, { key: 'Escape' })
    expect(onClose).toHaveBeenCalledTimes(2)
    fireEvent.click(screen.getByTestId('layer-preview-settings-backdrop'))
    expect(onClose).toHaveBeenCalledTimes(3)
    // No click leaves the modal for the panel's ancestors.
    expect(outer).not.toHaveBeenCalled()
  })
})
