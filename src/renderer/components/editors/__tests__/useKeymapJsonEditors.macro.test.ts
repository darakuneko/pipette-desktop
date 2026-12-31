// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom
// Applying the macro JSON editor.

import { describe, it, expect, vi } from 'vitest'
import { renderHook, act } from '@testing-library/react'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
  initReactI18next: { type: '3rdParty', init: () => {} },
}))

import { useKeymapJsonEditors } from '../useKeymapJsonEditors'
import type { MacroAction } from '../../../../shared/macro'

const text = (value: string): MacroAction[] => [{ type: 'text', text: value }]

async function apply(macros: MacroAction[][], options: { macroBuffer: number[]; macroBufferSize: number; macroSizeKnown?: boolean }) {
  const onSaveMacros = vi.fn().mockResolvedValue(undefined)
  const { result } = renderHook(() => useKeymapJsonEditors({ unlocked: true, onSaveMacros, vialProtocol: 6, ...options }))
  await act(() => result.current.macroJson.apply(macros))
  return onSaveMacros
}

describe('macro JSON editor', () => {
  it('writes a macro that the JSON leaves as it is back byte for byte', async () => {
    const onSaveMacros = await apply([text('a'), text('c')], { macroBuffer: [0x61, 1, 8, 0, 0x62, 0], macroBufferSize: 64 })
    expect(onSaveMacros.mock.calls[0][0]).toEqual([0x61, 1, 8, 0, 0x63, 0])
  })

  it('refuses macros larger than the keyboard has room for', async () => {
    await expect(apply([text('abcdef')], { macroBuffer: [0], macroBufferSize: 4 })).rejects.toThrow('editor.macro.memoryUsage')
  })

  it('takes no limit from a keyboard opened from a file', async () => {
    const onSaveMacros = await apply([text('abcdef')], { macroBuffer: [0x61, 0], macroBufferSize: 2, macroSizeKnown: false })
    expect(onSaveMacros).toHaveBeenCalled()
  })
})

describe('macro JSON editor and a macro that holds data it cannot show', () => {
  // `a`, then a control sequence that no action stands for.
  const BUFFER = { macroBuffer: [0x61, 1, 8, 0, 0x62, 0], macroBufferSize: 64 }

  it('refuses a change of it', async () => {
    await expect(apply([text('x'), text('b')], BUFFER))
      .rejects.toThrow('editor.macro.editTitle: editor.macro.unshownContent')
  })

  it('takes an empty list for it as Clear', async () => {
    const onSaveMacros = await apply([[], text('b')], BUFFER)
    expect(onSaveMacros.mock.calls[0][0]).toEqual([0, 0x62, 0])
  })
})
