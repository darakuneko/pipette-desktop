// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom
// Macros with data the editor cannot show, keys a keyboard's macros cannot
// hold, and macros with text that cannot be typed.

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { render, screen, fireEvent, act } from '@testing-library/react'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, values?: { bytes?: string }) => (values?.bytes === undefined ? key : `${key} ${values.bytes}`),
  }),
  initReactI18next: { type: '3rdParty', init: () => {} },
}))

vi.mock('../MacroRecorder', () => ({
  MacroRecorder: ({ disabled }: { disabled?: boolean }) => <button data-testid="record" disabled={disabled} />,
}))
/** What the key list and the popover pick: MO(1), which takes two bytes. */
vi.mock('../../keycodes/TabbedKeycodes', () => ({
  TabbedKeycodes: ({ onKeycodeSelect }: { onKeycodeSelect: (kc: { qmkId: string }) => void }) => (
    <>
      <button data-testid="pick-wide" onClick={() => onKeycodeSelect({ qmkId: 'MO(1)' })} />
      <button data-testid="pick-swap-hands" onClick={() => onKeycodeSelect({ qmkId: 'SH_TOGG' })} />
      <button data-testid="pick-stand-in" onClick={() => onKeycodeSelect({ qmkId: 'MAGIC_TOGGLE_GUI' })} />
    </>
  ),
}))
vi.mock('../../keycodes/KeyPopover', () => ({
  KeyPopover: (props: { onKeycodeSelect: (kc: { qmkId: string }) => void; onRawKeycodeSelect: (code: number) => void }) => (
    // Marked as the popover is, so a click in it is not one outside the picker.
    <div data-popover="key">
      <button data-testid="popover-key" onClick={() => props.onKeycodeSelect({ qmkId: 'MO(1)' })} />
      <button data-testid="popover-mods" onClick={() => props.onRawKeycodeSelect(0x0204)} />
    </div>
  ),
}))

/** Loading a favorite into the editor, as the favorites panel does. */
const favorite = vi.hoisted(() => ({ apply: (_data: unknown): void => {} }))
vi.mock('../../../hooks/useFavoriteStore', () => ({
  useFavoriteStore: ({ apply }: { apply: (data: unknown) => void }) => {
    favorite.apply = apply
    return { refreshEntries: () => {} }
  },
}))
vi.mock('../MacroFavoritesPanel', () => ({ MacroFavoritesPanel: () => null }))

import { MacroEditor } from '../MacroEditor'
import { getProtocol, setProtocol } from '../../../../shared/keycodes/keycodes'

const NOTE = 'editor.macro.unshownContent'

function setup(macroBuffer: number[], props: { initialMacro?: number; vialProtocol?: number; macroCount?: number } = {}) {
  const onSaveMacros = vi.fn().mockResolvedValue(undefined)
  render(
    <MacroEditor macroCount={props.macroCount ?? 2} macroBufferSize={64} macroBuffer={macroBuffer}
      vialProtocol={props.vialProtocol ?? 6} onSaveMacros={onSaveMacros} initialMacro={props.initialMacro ?? 0} unlocked />,
  )
  return onSaveMacros
}

const click = (testId: string): void => { fireEvent.click(screen.getByTestId(testId)) }
const save = async (): Promise<void> => { await act(async () => { click('macro-save') }) }
function typeText(value: string): void {
  click('macro-text-editor-btn')
  fireEvent.change(screen.getByTestId('macro-text-editor-textarea'), { target: { value } })
  click('macro-text-editor-apply')
}

describe('MacroEditor with a macro that holds data it cannot show', () => {
  // `a`, then a control sequence that no action stands for.
  const BUFFER = [0x61, 1, 8, 0, 0x62, 0]

  it('says so, shows the bytes and takes no edit', () => {
    setup(BUFFER)
    expect(screen.getByTestId('macro-unshown-note')).toHaveTextContent(`${NOTE} 61 01 08`)
    expect(screen.getByTestId('macro-add-action')).toBeDisabled()
    expect(screen.getByTestId('macro-text-editor-btn')).toBeDisabled()
    expect(screen.getByTestId('record')).toBeDisabled()
    expect(screen.getByPlaceholderText('editor.macro.text')).toBeDisabled()
    expect(screen.getByTestId('macro-clear')).toBeEnabled()
  })

  it('takes no favorite, and takes one once cleared', async () => {
    const onSaveMacros = setup(BUFFER)
    expect(() => favorite.apply([['text', 'z']])).toThrow()
    click('macro-clear')
    click('macro-clear')
    act(() => favorite.apply([['text', 'z']]))
    await save()
    expect(onSaveMacros.mock.calls[0][0]).toEqual([0x7a, 0, 0x62, 0])
  })

  it('says it of a macro that holds only such data, and Clear removes it', async () => {
    const onSaveMacros = setup([1, 8, 0, 0x62, 0])
    expect(screen.getByTestId('macro-unshown-note')).toHaveTextContent(`${NOTE} 01 08`)
    click('macro-clear')
    click('macro-clear')
    expect(screen.queryByTestId('macro-unshown-note')).not.toBeInTheDocument()
    expect(screen.getByTestId('macro-add-action')).toBeEnabled()
    await save()
    expect(onSaveMacros.mock.calls[0][0]).toEqual([0, 0x62, 0])
  })

  it('locks it again after Revert', () => {
    setup([1, 8, 0, 0x62, 0])
    click('macro-clear')
    click('macro-clear')
    click('macro-revert')
    click('macro-revert')
    expect(screen.getByTestId('macro-unshown-note')).toBeInTheDocument()
  })

  it('cuts a long one off after 24 bytes', () => {
    setup([1, 8, ...new Array(30).fill(0x61), 0], { macroCount: 1 })
    expect(screen.getByTestId('macro-unshown-note').textContent).toBe(`${NOTE} 01 08${' 61'.repeat(22)} …`)
  })

  it('has no note on a macro it shows in full', () => {
    setup(BUFFER, { initialMacro: 1 })
    expect(screen.queryByTestId('macro-unshown-note')).not.toBeInTheDocument()
  })
})

describe('MacroEditor and a two-byte key below the advanced macro protocol', () => {
  const REFUSED = 'editor.keymap.keyPopover.macroCodeUnsupported'
  // A tap of KC_A without the prefix of the advanced format.
  const BUFFER = [1, 4, 0]

  async function expectKept(onSaveMacros: ReturnType<typeof vi.fn>): Promise<void> {
    expect(screen.getByTestId('macro-refused-note')).toHaveTextContent(REFUSED)
    click('macro-close-edit')
    expect(screen.queryByTestId('macro-refused-note')).not.toBeInTheDocument()
    typeText('[["tap","KC_A"],["text","x"]]')
    await save()
    expect(onSaveMacros.mock.calls[0][0]).toEqual([1, 4, 0x78, 0])
  }

  it('is not taken from the key list', async () => {
    const onSaveMacros = setup(BUFFER, { vialProtocol: 1, macroCount: 1 })
    fireEvent.click(screen.getByTestId('keycode-field'))
    click('pick-wide')
    await expectKept(onSaveMacros)
  })

  it.each(['popover-key', 'popover-mods'])('is not taken from the %s of the popover', async (button) => {
    const onSaveMacros = setup(BUFFER, { vialProtocol: 1, macroCount: 1 })
    fireEvent.click(screen.getByTestId('keycode-field'))
    fireEvent.doubleClick(screen.getByTestId('keycode-field'))
    click(button)
    await expectKept(onSaveMacros)
  })
})

describe('MacroEditor and a key that protocol 5 has no number for', () => {
  const protocol = getProtocol()
  beforeEach(() => setProtocol(5))
  afterEach(() => setProtocol(protocol))

  it('takes a swap hands key, which it has a number for', async () => {
    const onSaveMacros = setup([0, 0], { vialProtocol: 5 })
    fireEvent.change(screen.getByTestId('macro-add-action'), { target: { value: 'tap' } })
    click('pick-swap-hands')
    expect(screen.queryByTestId('macro-refused-note')).not.toBeInTheDocument()
    // While a slot is edited, Save only takes the edit.
    click('macro-save')
    await save()
    // The two-byte form of a tap of SH_TOGG (0x56F0).
    expect(onSaveMacros.mock.calls[0][0]).toEqual([1, 5, 0xf0, 0x56, 0, 0])
  })

  it('does not take it', () => {
    setup([0, 0], { vialProtocol: 5 })
    fireEvent.change(screen.getByTestId('macro-add-action'), { target: { value: 'tap' } })
    click('pick-stand-in')
    expect(screen.getByTestId('macro-refused-note')).toHaveTextContent('editor.keymap.keyPopover.macroCodeUnsupported')
    expect(screen.queryByTestId('keycode-field')).not.toBeInTheDocument()
  })
})

describe('MacroEditor with text a macro cannot type', () => {
  // Macro 0 has a line feed.
  const BUFFER = [0x61, 0x0a, 0, 0x62, 0]

  it('saves another macro, with the bytes of that one as they are', async () => {
    const onSaveMacros = setup(BUFFER, { initialMacro: 1 })
    typeText('[["text","c"]]')
    await save()
    expect(onSaveMacros.mock.calls[0][0]).toEqual([0x61, 0x0a, 0, 0x63, 0])
  })

  it('does not save the same text typed again into a cleared macro', () => {
    // A byte that reads as the character it cannot type.
    setup([0xe9, 0, 0x62, 0])
    click('macro-clear')
    click('macro-clear')
    fireEvent.change(screen.getByTestId('macro-add-action'), { target: { value: 'text' } })
    fireEvent.change(screen.getByPlaceholderText('editor.macro.text'), { target: { value: '\u00e9' } })
    expect(screen.getByTestId('macro-save')).toBeDisabled()
  })

  it('does not save once that macro is changed and still has it', () => {
    setup(BUFFER)
    fireEvent.change(screen.getByPlaceholderText('editor.macro.text'), { target: { value: 'b\u00e9' } })
    expect(screen.getByTestId('macro-save')).toBeDisabled()
  })
})
