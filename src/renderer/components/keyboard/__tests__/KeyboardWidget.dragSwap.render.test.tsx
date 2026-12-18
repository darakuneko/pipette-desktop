// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

// A drag only re-renders the widget's own overlay: every memoized key and
// encoder widget keeps its props through the drag and does not render again.

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { memo } from 'react'
import { render, fireEvent } from '@testing-library/react'
import type { KleKey } from '../../../../shared/kle/types'
import { makeKey } from './kle-test-keys'

const renders = { key: 0, encoder: 0 }

vi.mock('../KeyWidget', () => ({
  KeyWidget: memo(function KeyWidget({ kleKey }: { kleKey: KleKey }) {
    renders.key++
    return <g data-key-pos={`${kleKey.row},${kleKey.col}`}><rect /></g>
  }),
}))

vi.mock('../EncoderWidget', () => ({
  EncoderWidget: memo(function EncoderWidget({ kleKey }: { kleKey: KleKey }) {
    renders.encoder++
    return <g data-encoder-pos={`${kleKey.encoderIdx},${kleKey.encoderDir}`}><circle /></g>
  }),
}))

import { KeyboardWidget } from '../KeyboardWidget'

const KEYS: KleKey[] = [
  makeKey({ x: 0, row: 0, col: 0 }),
  makeKey({ x: 1, row: 0, col: 1 }),
  makeKey({ x: 2, row: 0, col: 2 }),
  makeKey({ x: 3, row: -1, col: -1, encoderIdx: 0, encoderDir: 0 }),
]
const KEYCODES = new Map([['0,0', 'KC_A'], ['0,1', 'KC_B'], ['0,2', 'KC_C']])
const HANDLERS = { onPress: vi.fn(), onDragStart: vi.fn(), onDragEnd: vi.fn(), onSwap: vi.fn() }

let underPointer: Element | null = null

describe('KeyboardWidget — drag to swap rendering', () => {
  beforeEach(() => {
    renders.key = 0
    renders.encoder = 0
    Object.defineProperty(document, 'elementFromPoint', { configurable: true, value: () => underPointer })
  })
  afterEach(() => {
    delete (document as { elementFromPoint?: unknown }).elementFromPoint
  })

  it('does not re-render the key and encoder widgets while dragging', () => {
    const { container } = render(<KeyboardWidget keys={KEYS} keycodes={KEYCODES} keySwap={HANDLERS} />)
    const slot = (sel: string) => container.querySelector(sel)!
    expect(renders).toEqual({ key: 3, encoder: 1 })
    fireEvent.pointerDown(slot('[data-key-pos="0,0"]'), { button: 0, pointerId: 1, clientX: 0, clientY: 0 })
    for (const [x, sel] of [[10, '[data-key-pos="0,1"]'], [20, '[data-key-pos="0,2"]'], [30, '[data-encoder-pos="0,0"]']] as const) {
      underPointer = slot(sel)
      fireEvent.pointerMove(window, { pointerId: 1, clientX: x, clientY: 0 })
    }
    expect(container.querySelector('[data-testid="key-drag-target"]')).not.toBeNull()
    fireEvent.pointerUp(window, { button: 0, pointerId: 1, clientX: 30, clientY: 0 })
    expect(HANDLERS.onSwap).toHaveBeenCalledTimes(1)
    expect(renders).toEqual({ key: 3, encoder: 1 })
  })
})
