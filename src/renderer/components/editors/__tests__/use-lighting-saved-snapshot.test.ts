// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { describe, expect, it } from 'vitest'
import { act, renderHook } from '@testing-library/react'
import { LIGHTING_SAVED_EVENT, useLightingSavedSnapshot } from '../use-lighting-saved-snapshot'

describe('useLightingSavedSnapshot', () => {
  it('keeps the first values until a save outside the editor resets it to the values shown', () => {
    const { result, rerender } = renderHook(({ value }) => useLightingSavedSnapshot({ v: value }), { initialProps: { value: 1 } })
    rerender({ value: 2 })
    expect(result.current[0]).toEqual({ v: 1 })
    act(() => {
      window.dispatchEvent(new Event(LIGHTING_SAVED_EVENT))
    })
    expect(result.current[0]).toEqual({ v: 2 })
  })
})
