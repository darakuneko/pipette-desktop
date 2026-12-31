// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom
//
// The keyboard's macro memory as a limit of Save, with the real serializer.

import { describe, it, expect, vi, beforeEach, type Mock } from 'vitest'
import { render, screen, fireEvent, act } from '@testing-library/react'
import type { MacroAction } from '../../../../shared/macro'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, opts?: Record<string, unknown>) =>
      key === 'editor.macro.memoryUsage' ? `${opts?.used} / ${opts?.total}` : key,
  }),
  initReactI18next: { type: '3rdParty', init: () => {} },
}))

vi.mock('../../../i18n', () => ({
  default: { changeLanguage: vi.fn() },
}))

vi.mock('../../../hooks/useAppConfig', () => ({
  useAppConfig: () => ({ config: { defaultBasicViewType: 'list', defaultSplitKeyMode: 'split' }, loading: false, set: vi.fn() }),
}))

vi.mock('../MacroRecorder', () => ({
  MacroRecorder: () => <button>Record</button>,
}))

vi.mock('../FavoriteStoreContent', () => ({
  FavoriteStoreContent: () => null,
}))

Object.defineProperty(window, 'vialAPI', {
  value: { favoriteStoreList: vi.fn().mockResolvedValue({ success: true, entries: [] }) },
  writable: true,
})

import { MacroEditor } from '../MacroEditor'

// Two macros, each with its terminator: four characters fill six bytes.
const FITS = 'aaaa'
const TOO_LONG = 'aaaaa'

describe('MacroEditor macro memory', () => {
  let onSaveMacros: Mock<(buffer: number[], parsedMacros?: MacroAction[][]) => Promise<void>>

  beforeEach(() => {
    onSaveMacros = vi.fn().mockResolvedValue(undefined)
  })

  function editor(unlocked: boolean, macroSizeKnown = true) {
    return (
      <MacroEditor
        macroCount={2}
        macroBufferSize={6}
        macroBuffer={[0x61, 0, 0]}
        vialProtocol={6}
        macroSizeKnown={macroSizeKnown}
        onSaveMacros={onSaveMacros}
        unlocked={unlocked}
        onUnlock={vi.fn()}
      />
    )
  }

  const type = (text: string): void => {
    fireEvent.change(screen.getByDisplayValue(/^a+$/), { target: { value: text } })
  }
  const save = async (): Promise<void> => {
    await act(async () => { fireEvent.click(screen.getByTestId('macro-save')) })
  }

  it('saves macros that fill the memory exactly', async () => {
    render(editor(true))
    type(FITS)
    expect(screen.getByTestId('macro-memory')).toHaveTextContent('6 / 6')
    expect(screen.getByTestId('macro-memory')).not.toHaveClass('text-danger')
    await save()
    expect(onSaveMacros).toHaveBeenCalledWith([0x61, 0x61, 0x61, 0x61, 0, 0], expect.anything())
  })

  it('refuses one byte more until it fits again', async () => {
    render(editor(true))
    type(TOO_LONG)
    expect(screen.getByTestId('macro-memory')).toHaveTextContent('7 / 6')
    expect(screen.getByTestId('macro-memory')).toHaveClass('text-danger')
    expect(screen.getByTestId('macro-save')).toBeDisabled()
    await save()
    expect(onSaveMacros).not.toHaveBeenCalled()
    type(FITS)
    expect(screen.getByTestId('macro-save')).toBeEnabled()
  })

  it('lets the macros of an opened file grow, as the size of its keyboard is not known', async () => {
    render(editor(true, false))
    type(TOO_LONG)
    expect(screen.getByTestId('macro-memory')).not.toHaveClass('text-danger')
    await save()
    expect(onSaveMacros).toHaveBeenCalledOnce()
  })

  it('does not save macros that outgrew the memory while waiting for the unlock', async () => {
    const { rerender } = render(editor(false))
    type(FITS)
    await save()
    type(TOO_LONG)
    await act(async () => { rerender(editor(true)) })
    expect(onSaveMacros).not.toHaveBeenCalled()
  })
})
