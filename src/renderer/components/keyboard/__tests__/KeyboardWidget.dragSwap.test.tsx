// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

// Drag-to-swap on the root <svg>: a left press on a key or encoder slot that
// moves past the threshold becomes a drag, and the release over another slot
// reports both slots through `keySwap.onSwap`. jsdom has no hit testing, so
// `document.elementFromPoint` is stubbed to return whichever element the
// test says is under the pointer.

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { render, fireEvent, act } from '@testing-library/react'
import { KeyboardWidget } from '../KeyboardWidget'
import type { KleKey } from '../../../../shared/kle/types'
import { makeKey } from './kle-test-keys'

vi.mock('../../../../shared/keycodes/keycodes', () => ({
  keycodeLabel: (kc: string) => kc,
  isMask: (kc: string) => kc === 'LT_MASK',
  findOuterKeycode: () => ({ qmkId: 'LT0' }),
  findInnerKeycode: () => ({ qmkId: 'KC_A' }),
}))

const KEY_A: KleKey = makeKey({ x: 0, y: 0, row: 0, col: 0 })
const KEY_B: KleKey = makeKey({ x: 1, y: 0, row: 0, col: 1 })
const KEY_MASK: KleKey = makeKey({ x: 2, y: 0, row: 0, col: 2 })
const ENC_CW: KleKey = makeKey({ x: 3, y: 0, row: -1, col: -1, encoderIdx: 0, encoderDir: 0 })
const ENC_CCW: KleKey = makeKey({ x: 4, y: 0, row: -1, col: -1, encoderIdx: 0, encoderDir: 1 })

let underPointer: Element | null = null

function makeHandlers() {
  return { onPress: vi.fn(), onDragStart: vi.fn(), onDragEnd: vi.fn(), onSwap: vi.fn() }
}

function renderWidget(props: Partial<Parameters<typeof KeyboardWidget>[0]> = {}) {
  const keycodes = new Map([['0,0', 'KC_A'], ['0,1', 'KC_B'], ['0,2', 'LT_MASK']])
  const encoderKeycodes = new Map<string, [string, string]>([['0', ['KC_VOLU', 'KC_VOLD']]])
  const utils = render(
    <KeyboardWidget
      keys={[KEY_A, KEY_B, KEY_MASK, ENC_CW, ENC_CCW]}
      keycodes={keycodes}
      encoderKeycodes={encoderKeycodes}
      {...props}
    />,
  )
  const svg = utils.container.querySelector('svg')!
  const slot = (selector: string): Element => {
    const el = utils.container.querySelector(selector)
    if (!el) throw new Error(`${selector} not rendered`)
    return el
  }
  return { ...utils, svg, slot }
}

function press(el: Element, init: PointerEventInit = {}): void {
  fireEvent.pointerDown(el, { button: 0, pointerId: 1, clientX: 10, clientY: 10, ...init })
}

function moveTo(x: number, over: Element | null, init: PointerEventInit = {}): void {
  underPointer = over
  fireEvent.pointerMove(window, { pointerId: 1, clientX: x, clientY: 10, ...init })
}

function release(x: number, over: Element | null): void {
  underPointer = over
  fireEvent.pointerUp(window, { button: 0, pointerId: 1, clientX: x, clientY: 10 })
}

function drag(from: Element, to: Element | null): void {
  press(from)
  moveTo(30, to)
  release(30, to)
}

describe('KeyboardWidget — drag to swap', () => {
  beforeEach(() => {
    underPointer = null
    Object.defineProperty(document, 'elementFromPoint', { configurable: true, value: () => underPointer })
  })
  afterEach(() => {
    delete (document as { elementFromPoint?: unknown }).elementFromPoint
  })

  it('does not start a drag until the pointer moves past the threshold', () => {
    const h = makeHandlers()
    const { slot, svg } = renderWidget({ keySwap: h })
    press(slot('[data-key-pos="0,0"]'))
    expect(h.onPress).toHaveBeenCalledTimes(1)
    moveTo(13, slot('[data-key-pos="0,1"]'))
    expect(h.onDragStart).not.toHaveBeenCalled()
    expect(svg.querySelector('[data-testid="key-drag-source"]')).toBeNull()
    moveTo(15, slot('[data-key-pos="0,1"]'))
    expect(h.onDragStart).toHaveBeenCalledTimes(1)
    expect(svg.querySelector('[data-testid="key-drag-source"]')).not.toBeNull()
    expect(svg.querySelector('[data-testid="key-drag-target"]')).not.toBeNull()
  })

  it('a press released below the threshold stays a plain click', () => {
    const h = makeHandlers()
    const onKeyClick = vi.fn()
    const { slot } = renderWidget({ keySwap: h, onKeyClick })
    const a = slot('[data-key-pos="0,0"]')
    press(a)
    moveTo(12, a)
    release(12, a)
    fireEvent.click(a)
    expect(h.onSwap).not.toHaveBeenCalled()
    expect(onKeyClick).toHaveBeenCalledTimes(1)
  })

  it('swaps key with key', () => {
    const h = makeHandlers()
    const { slot } = renderWidget({ keySwap: h })
    drag(slot('[data-key-pos="0,0"]'), slot('[data-key-pos="0,1"]'))
    expect(h.onSwap).toHaveBeenCalledWith({ kind: 'key', row: 0, col: 0 }, { kind: 'key', row: 0, col: 1 })
    expect(h.onDragEnd).toHaveBeenCalledTimes(1)
  })

  it('swaps key with an encoder direction, and encoder with encoder', () => {
    const h = makeHandlers()
    const { slot } = renderWidget({ keySwap: h })
    drag(slot('[data-key-pos="0,0"]'), slot('[data-encoder-pos="0,1"]'))
    expect(h.onSwap).toHaveBeenLastCalledWith({ kind: 'key', row: 0, col: 0 }, { kind: 'encoder', idx: 0, dir: 1 })
    drag(slot('[data-encoder-pos="0,0"]'), slot('[data-encoder-pos="0,1"]'))
    expect(h.onSwap).toHaveBeenLastCalledWith({ kind: 'encoder', idx: 0, dir: 0 }, { kind: 'encoder', idx: 0, dir: 1 })
  })

  it('a drag from the inner (tap) rect of a masked key moves the whole key', () => {
    const h = makeHandlers()
    const { slot } = renderWidget({ keySwap: h })
    drag(slot('[data-key-pos="0,2"] [data-testid="mask-inner-rect"]'), slot('[data-key-pos="0,0"]'))
    expect(h.onSwap).toHaveBeenCalledWith({ kind: 'key', row: 0, col: 2 }, { kind: 'key', row: 0, col: 0 })
  })

  it('reads the drop target at the release point', () => {
    const h = makeHandlers()
    const { slot } = renderWidget({ keySwap: h })
    press(slot('[data-key-pos="0,0"]'))
    moveTo(30, slot('[data-key-pos="0,1"]'))
    release(40, slot('[data-encoder-pos="0,0"]'))
    expect(h.onSwap).toHaveBeenCalledWith({ kind: 'key', row: 0, col: 0 }, { kind: 'encoder', idx: 0, dir: 0 })
  })

  it('does not report a drop on the same slot, on empty space or outside the keyboard', () => {
    const h = makeHandlers()
    const { slot, svg } = renderWidget({ keySwap: h })
    const a = slot('[data-key-pos="0,0"]')
    drag(a, a)
    drag(a, svg)
    drag(a, null)
    const outside = document.createElement('div')
    document.body.appendChild(outside)
    drag(a, outside)
    outside.remove()
    expect(h.onSwap).not.toHaveBeenCalled()
    expect(h.onDragEnd).toHaveBeenCalledTimes(4)
  })

  it('suppresses the click that follows a drag, once', () => {
    const onKeyClick = vi.fn()
    const onKeyDoubleClick = vi.fn()
    const { slot } = renderWidget({ keySwap: makeHandlers(), onKeyClick, onKeyDoubleClick })
    const a = slot('[data-key-pos="0,0"]')
    const b = slot('[data-key-pos="0,1"]')
    drag(a, b)
    fireEvent.click(b)
    fireEvent.doubleClick(b)
    expect(onKeyClick).not.toHaveBeenCalled()
    expect(onKeyDoubleClick).not.toHaveBeenCalled()
    // The next press clears the suppression.
    press(b)
    release(10, b)
    fireEvent.click(b)
    expect(onKeyClick).toHaveBeenCalledTimes(1)
  })

  it('keeps a click on the surrounding pane from firing after a drag (drop on the same key)', () => {
    const paneClick = vi.fn()
    const { container } = render(
      <div onClick={paneClick}>
        <KeyboardWidget keys={[KEY_A, KEY_B]} keycodes={new Map()} keySwap={makeHandlers()} />
      </div>,
    )
    const a = container.querySelector('[data-key-pos="0,0"]')!
    drag(a, a)
    fireEvent.click(a)
    expect(paneClick).not.toHaveBeenCalled()
  })

  it('Escape cancels the drag and does not reach the editor', () => {
    const h = makeHandlers()
    const editorEscape = vi.fn()
    window.addEventListener('keydown', editorEscape)
    const { slot, svg } = renderWidget({ keySwap: h })
    press(slot('[data-key-pos="0,0"]'))
    moveTo(30, slot('[data-key-pos="0,1"]'))
    fireEvent.keyDown(document.body, { key: 'Escape' })
    expect(editorEscape).not.toHaveBeenCalled()
    expect(h.onDragEnd).toHaveBeenCalledTimes(1)
    expect(svg.querySelector('[data-testid="key-drag-source"]')).toBeNull()
    release(30, slot('[data-key-pos="0,1"]'))
    expect(h.onSwap).not.toHaveBeenCalled()
    window.removeEventListener('keydown', editorEscape)
  })

  it('Escape without a drag is left to the editor', () => {
    const editorEscape = vi.fn()
    window.addEventListener('keydown', editorEscape)
    const { slot } = renderWidget({ keySwap: makeHandlers() })
    press(slot('[data-key-pos="0,0"]'))
    fireEvent.keyDown(document.body, { key: 'Escape' })
    expect(editorEscape).toHaveBeenCalledTimes(1)
    window.removeEventListener('keydown', editorEscape)
  })

  it.each([
    ['pointercancel', () => fireEvent.pointerCancel(window, { pointerId: 1 })],
    ['window blur', () => fireEvent.blur(window)],
  ])('%s cancels the drag', (_name, cancel) => {
    const h = makeHandlers()
    const { slot, svg } = renderWidget({ keySwap: h })
    press(slot('[data-key-pos="0,0"]'))
    moveTo(30, slot('[data-key-pos="0,1"]'))
    act(() => { cancel() })
    expect(h.onDragEnd).toHaveBeenCalledTimes(1)
    expect(svg.querySelector('[data-testid="key-drag-target"]')).toBeNull()
    release(30, slot('[data-key-pos="0,1"]'))
    expect(h.onSwap).not.toHaveBeenCalled()
  })

  it('losing pointer capture cancels the drag', () => {
    const h = makeHandlers()
    const { slot, svg } = renderWidget({ keySwap: h })
    const setPointerCapture = vi.fn()
    Object.assign(svg, { setPointerCapture, hasPointerCapture: () => false, releasePointerCapture: vi.fn() })
    press(slot('[data-key-pos="0,0"]'))
    moveTo(13, slot('[data-key-pos="0,0"]'))
    expect(setPointerCapture).not.toHaveBeenCalled()
    moveTo(30, slot('[data-key-pos="0,1"]'))
    expect(setPointerCapture).toHaveBeenCalledWith(1)
    fireEvent(svg, new Event('lostpointercapture'))
    expect(h.onDragEnd).toHaveBeenCalledTimes(1)
    release(30, slot('[data-key-pos="0,1"]'))
    expect(h.onSwap).not.toHaveBeenCalled()
  })

  it('a key losing an implicit (touch) capture to the svg does not cancel the drag', () => {
    const h = makeHandlers()
    const { slot, svg } = renderWidget({ keySwap: h })
    Object.assign(svg, { setPointerCapture: vi.fn(), hasPointerCapture: () => false, releasePointerCapture: vi.fn() })
    press(slot('[data-key-pos="0,0"]'))
    moveTo(30, slot('[data-key-pos="0,1"]'))
    fireEvent(slot('[data-key-pos="0,0"]'), new Event('lostpointercapture', { bubbles: true }))
    expect(h.onDragEnd).not.toHaveBeenCalled()
    release(30, slot('[data-key-pos="0,1"]'))
    expect(h.onSwap).toHaveBeenCalledWith({ kind: 'key', row: 0, col: 0 }, { kind: 'key', row: 0, col: 1 })
  })

  it.each([
    ['Ctrl', { ctrlKey: true }],
    ['Shift', { shiftKey: true }],
    ['Meta', { metaKey: true }],
    ['the right button', { button: 2 }],
    ['the middle button', { button: 1 }],
  ])('does not start with %s', (_name, init) => {
    const h = makeHandlers()
    const { slot } = renderWidget({ keySwap: h })
    press(slot('[data-key-pos="0,0"]'), init)
    moveTo(30, slot('[data-key-pos="0,1"]'))
    release(30, slot('[data-key-pos="0,1"]'))
    expect(h.onPress).not.toHaveBeenCalled()
    expect(h.onDragStart).not.toHaveBeenCalled()
    expect(h.onSwap).not.toHaveBeenCalled()
  })

  it('does nothing when readOnly or without keySwap', () => {
    const h = makeHandlers()
    const { slot, unmount } = renderWidget({ keySwap: h, readOnly: true })
    drag(slot('[data-key-pos="0,0"]'), slot('[data-key-pos="0,1"]'))
    expect(h.onPress).not.toHaveBeenCalled()
    expect(h.onSwap).not.toHaveBeenCalled()
    unmount()
    const onKeyClick = vi.fn()
    const second = renderWidget({ onKeyClick })
    const a = second.slot('[data-key-pos="0,0"]')
    drag(a, second.slot('[data-key-pos="0,1"]'))
    fireEvent.click(a)
    expect(onKeyClick).toHaveBeenCalledTimes(1)
  })

  it('a press outside any key or encoder never starts a drag', () => {
    const h = makeHandlers()
    const { svg, slot } = renderWidget({ keySwap: h })
    press(svg)
    moveTo(30, slot('[data-key-pos="0,1"]'))
    release(30, slot('[data-key-pos="0,1"]'))
    expect(h.onPress).not.toHaveBeenCalled()
    expect(h.onSwap).not.toHaveBeenCalled()
  })

  it('withdrawing keySwap mid-drag cancels it', () => {
    const h = makeHandlers()
    const { slot, rerender, svg } = renderWidget({ keySwap: h })
    press(slot('[data-key-pos="0,0"]'))
    moveTo(30, slot('[data-key-pos="0,1"]'))
    rerender(<KeyboardWidget keys={[KEY_A, KEY_B, KEY_MASK, ENC_CW, ENC_CCW]} keycodes={new Map()} />)
    expect(h.onDragEnd).toHaveBeenCalledTimes(1)
    expect(svg.querySelector('[data-testid="key-drag-source"]')).toBeNull()
    release(30, slot('[data-key-pos="0,1"]'))
    expect(h.onSwap).not.toHaveBeenCalled()
  })

  it('shows the grabbing cursor only while dragging', () => {
    const { slot, svg } = renderWidget({ keySwap: makeHandlers() })
    press(slot('[data-key-pos="0,0"]'))
    expect(svg.getAttribute('class')).not.toContain('cursor-grabbing')
    moveTo(30, slot('[data-key-pos="0,1"]'))
    expect(svg.getAttribute('class')).toContain('cursor-grabbing')
    release(30, slot('[data-key-pos="0,1"]'))
    expect(svg.getAttribute('class')).not.toContain('cursor-grabbing')
  })
})

