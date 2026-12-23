// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom
// The key popover's Code tab as the macro editor opens it: the real popover
// and macro modules, so the editor's limit on macro keycodes applies.

import { describe, it, expect, vi } from 'vitest'
import { render, screen, fireEvent } from '@testing-library/react'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
  initReactI18next: { type: '3rdParty', init: () => {} },
}))

vi.mock('../MacroRecorder', () => ({
  MacroRecorder: () => null,
}))

vi.mock('../../keycodes/TabbedKeycodes', () => ({
  TabbedKeycodes: () => null,
}))

import { MacroEditor } from '../MacroEditor'

describe('MacroEditor key popover Code tab', () => {
  function openCodeTab(vialProtocol: number): void {
    render(
      <MacroEditor
        macroCount={1}
        macroBufferSize={512}
        macroBuffer={[0]}
        vialProtocol={vialProtocol}
        parsedMacros={[[{ type: 'tap', keycodes: [] }]]}
        onSaveMacros={vi.fn()}
        isDummy
      />,
    )
    fireEvent.click(screen.getByTestId('macro-edit-action'))
    fireEvent.doubleClick(screen.getByTestId('macro-add-keycode'))
    fireEvent.click(screen.getByTestId('popover-tab-code'))
  }

  function type(hex: string): void {
    fireEvent.change(screen.getByTestId('popover-hex-input'), { target: { value: hex } })
  }

  it('refuses a value the macro format cannot hold', () => {
    openCodeTab(6)
    type('FF05')
    expect(screen.getByTestId('popover-code-apply')).toBeDisabled()
    expect(screen.getByText('editor.keymap.keyPopover.macroCodeUnsupported')).toBeInTheDocument()

    type('7E45')
    expect(screen.getByTestId('popover-code-apply')).toBeEnabled()
  })

  it('refuses a two-byte value below the advanced macro protocol', () => {
    openCodeTab(1)
    type('7E45')
    expect(screen.getByTestId('popover-code-apply')).toBeDisabled()
  })
})
