// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom
//
// Layer names of an open .pipette file belong to the file: renaming one must
// not reach the settings of the real keyboard with the same uid.

import { describe, it, expect, vi } from 'vitest'
import { renderHook, act } from '@testing-library/react'
import { useKeyboard } from '../useKeyboard'
import type { VilFile } from '../../../shared/types/protocol'
import { VALID_VIL } from './fixtures/valid-vil'

const FILE: VilFile = {
  ...VALID_VIL,
  version: 2,
  definition: { name: 'Fake KB', matrix: { rows: 1, cols: 2 }, layouts: { keymap: [['0,0', '0,1']] } },
  keymap: { '0,0,0': 4, '0,0,1': 5 },
  layerNames: ['From file'],
}

describe('useKeyboard layer names of an open .pipette file', () => {
  it('renames in the open file without saving to the keyboard settings', () => {
    const save = vi.fn()
    const { result } = renderHook(() => useKeyboard())
    result.current.setSaveLayerNamesCallback(save)
    act(() => { result.current.loadPipetteFile(FILE) })

    act(() => { result.current.setLayerName(0, 'Renamed') })

    expect(save).not.toHaveBeenCalled()
    expect(result.current.layerNames[0]).toBe('Renamed')
    // What a save of the file writes.
    expect(result.current.serialize().layerNames?.[0]).toBe('Renamed')
  })
})
