// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom
// Saving one macro leaves the bytes of the others as the keyboard holds them.

import { describe, it, expect, vi } from 'vitest'
import { render, screen, fireEvent, act } from '@testing-library/react'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string, values?: { used?: number }) => (values?.used === undefined ? key : `${key} ${values.used}`) }),
  initReactI18next: { type: '3rdParty', init: () => {} },
}))

vi.mock('../MacroRecorder', () => ({ MacroRecorder: () => null }))
vi.mock('../../keycodes/TabbedKeycodes', () => ({ TabbedKeycodes: () => null }))

import { MacroEditor } from '../MacroEditor'

/** Macro 0 is `a` and a control sequence that no action stands for. */
const BUFFER = [0x61, 1, 8, 0, 0x62, 0]

describe('MacroEditor save', () => {
  it('writes an unedited macro back byte for byte', async () => {
    const onSaveMacros = vi.fn().mockResolvedValue(undefined)
    render(
      <MacroEditor macroCount={2} macroBufferSize={64} macroBuffer={BUFFER} vialProtocol={6}
        onSaveMacros={onSaveMacros} initialMacro={1} unlocked />,
    )
    expect(screen.getByTestId('macro-memory')).toHaveTextContent('editor.macro.memoryUsage 6')
    fireEvent.click(screen.getByTestId('macro-text-editor-btn'))
    fireEvent.change(screen.getByTestId('macro-text-editor-textarea'), { target: { value: '[["text","c"]]' } })
    fireEvent.click(screen.getByTestId('macro-text-editor-apply'))
    await act(async () => { fireEvent.click(screen.getByTestId('macro-save')) })
    expect(onSaveMacros.mock.calls[0][0]).toEqual([0x61, 1, 8, 0, 0x63, 0])
  })
})
