// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom
// The recorder against the names a browser gives in `KeyboardEvent.key`.

import { describe, it, expect, vi } from 'vitest'
import { render, screen, fireEvent } from '@testing-library/react'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
  initReactI18next: { type: '3rdParty', init: () => {} },
}))

import { MacroRecorder } from '../MacroRecorder'
import { deserialize } from '../../../../shared/keycodes/keycodes'

function record(key: string): unknown {
  const onRecordComplete = vi.fn()
  const { unmount } = render(<MacroRecorder onRecordComplete={onRecordComplete} />)
  fireEvent.click(screen.getByRole('button'))
  fireEvent.keyDown(document, { key })
  fireEvent.keyUp(document, { key })
  fireEvent.click(screen.getByRole('button'))
  unmount()
  return onRecordComplete.mock.calls[0][0]
}

describe('MacroRecorder', () => {
  it.each([
    [' ', 'KC_SPACE'],
    ['ArrowUp', 'KC_UP'],
    ['ArrowDown', 'KC_DOWN'],
    ['ArrowLeft', 'KC_LEFT'],
    ['ArrowRight', 'KC_RIGHT'],
    ['Control', 'KC_LCTRL'],
    ['Escape', 'KC_ESCAPE'],
    ['PageUp', 'KC_PGUP'],
    ['PageDown', 'KC_PGDOWN'],
    ['CapsLock', 'KC_CAPSLOCK'],
    ['NumLock', 'KC_NUMLOCK'],
    ['ScrollLock', 'KC_SCROLLLOCK'],
    ['ContextMenu', 'KC_APPLICATION'],
    // The Windows key, as WebKitGTK and as other engines name it.
    ['Super', 'KC_LGUI'],
    ['Meta', 'KC_LGUI'],
    ['Enter', 'KC_ENTER'],
    ['Shift', 'KC_LSHIFT'],
    ['Alt', 'KC_LALT'],
    ['Tab', 'KC_TAB'],
    ['Backspace', 'KC_BSPACE'],
    ['Delete', 'KC_DELETE'],
    ['F5', 'KC_F5'],
  ])('records %j as %s', (key, qmkId) => {
    expect(record(key)).toEqual([{ type: 'tap', keycodes: [deserialize(qmkId)] }])
  })

  it('records a letter as text', () => {
    expect(record('a')).toEqual([{ type: 'text', text: 'a' }])
  })
})

/** A key going down or up, or time passing (ms). `key` is what the browser
 *  names it, `code` the physical key. */
type Step = ['down' | 'up', string, string?] | ['wait', number] | ['blur']

function play(steps: Step[]): unknown[] {
  vi.useFakeTimers()
  const onRecordComplete = vi.fn()
  const { unmount } = render(<MacroRecorder onRecordComplete={onRecordComplete} />)
  fireEvent.click(screen.getByRole('button'))
  for (const step of steps) {
    if (step[0] === 'wait') vi.advanceTimersByTime(step[1])
    else if (step[0] === 'blur') fireEvent.blur(window)
    else if (step[0] === 'down') fireEvent.keyDown(document, { key: step[1], code: step[2] ?? step[1] })
    else fireEvent.keyUp(document, { key: step[1], code: step[2] ?? step[1] })
  }
  fireEvent.click(screen.getByRole('button'))
  unmount()
  vi.useRealTimers()
  return onRecordComplete.mock.calls[0][0]
}

const kc = (qmkId: string): number => deserialize(qmkId)
const tap = (qmkId: string) => ({ type: 'tap', keycodes: [kc(qmkId)] })
const down = (qmkId: string) => ({ type: 'down', keycodes: [kc(qmkId)] })
const up = (qmkId: string) => ({ type: 'up', keycodes: [kc(qmkId)] })
const text = (value: string) => ({ type: 'text', text: value })

describe('MacroRecorder – the order of keys', () => {
  it.each([
    ['Ctrl is released last', [['up', 'c'], ['up', 'Control']]],
    ['Ctrl is released first', [['up', 'Control'], ['up', 'c']]],
  ] as [string, Step[]][])('writes Ctrl+C around the C when %s', (_name, releases) => {
    const steps: Step[] = [['down', 'Control'], ['wait', 60], ['down', 'c'], ['wait', 60], ...releases]
    expect(play(steps)).toEqual([down('KC_LCTRL'), tap('KC_C'), up('KC_LCTRL')])
  })

  it('writes Shift+a as the letter inside Shift', () => {
    expect(play([
      ['down', 'Shift', 'ShiftLeft'], ['wait', 40], ['down', 'A', 'KeyA'], ['wait', 40],
      ['up', 'Shift', 'ShiftLeft'], ['up', 'a', 'KeyA'],
    ])).toEqual([down('KC_LSHIFT'), text('a'), up('KC_LSHIFT')])
  })

  it('keeps consecutive letters inside Shift in one text, and the ones after it in another', () => {
    expect(play([
      ['down', 'Shift'], ['down', 'h'], ['up', 'h'], ['down', 'i'], ['up', 'i'], ['up', 'Shift'],
      ['down', 'x'], ['up', 'x'],
    ])).toEqual([down('KC_LSHIFT'), text('hi'), up('KC_LSHIFT'), text('x')])
  })

  it('nests two modifiers around a key', () => {
    expect(play([
      ['down', 'Control'], ['down', 'Alt'], ['down', 'Delete'], ['up', 'Delete'], ['up', 'Alt'], ['up', 'Control'],
    ])).toEqual([down('KC_LCTRL'), down('KC_LALT'), tap('KC_DELETE'), up('KC_LALT'), up('KC_LCTRL')])
  })

  it.each([
    ['the first is released first', [['up', 'a'], ['up', 'b']]],
    ['the first is held long after the second is released', [['up', 'b'], ['wait', 250], ['up', 'a']]],
  ] as [string, Step[]][])('writes letters rolled over into each other as text when %s', (_name, releases) => {
    expect(play([['down', 'a'], ['wait', 80], ['down', 'b'], ...releases])).toEqual([text('ab')])
  })

  it('writes a letter held longer than a tap around the keys pressed during it', () => {
    expect(play([
      ['down', 'w'], ['wait', 300], ['down', ' '], ['up', ' '], ['up', 'w'],
    ])).toEqual([down('KC_W'), tap('KC_SPACE'), up('KC_W')])
  })

  it('writes a key pressed alone by how long it was held', () => {
    expect(play([['down', 'Control'], ['up', 'Control']])).toEqual([tap('KC_LCTRL')])
    expect(play([['down', 'Control'], ['wait', 300], ['up', 'Control']])).toEqual([down('KC_LCTRL'), up('KC_LCTRL')])
    expect(play([['down', 'a'], ['wait', 300], ['up', 'a']])).toEqual([down('KC_A'), up('KC_A')])
    expect(play([['down', 'a'], ['up', 'a'], ['wait', 300], ['down', 'b'], ['up', 'b']])).toEqual([text('ab')])
  })

  it('closes the keys still held when the recording stops, the last pressed first', () => {
    expect(play([['down', 'Control'], ['down', 'Shift'], ['down', 't'], ['up', 't']]))
      .toEqual([down('KC_LCTRL'), down('KC_LSHIFT'), tap('KC_T'), up('KC_LSHIFT'), up('KC_LCTRL')])
  })

  it('closes the keys held when the window loses the focus, as their release goes elsewhere', () => {
    expect(play([
      ['down', 'Alt'], ['down', 'Tab'], ['blur'], ['wait', 1000], ['down', 'a'], ['up', 'a'],
    ])).toEqual([
      { type: 'down', keycodes: [deserialize('KC_LALT')] },
      { type: 'tap', keycodes: [deserialize('KC_TAB')] },
      { type: 'up', keycodes: [deserialize('KC_LALT')] },
      { type: 'text', text: 'a' },
    ])
  })

  it('closes a key whose release is not reported while Command is held', () => {
    expect(play([
      ['down', 'Meta'], ['down', 'c'], ['up', 'Meta'], ['wait', 1000], ['down', 'a'], ['up', 'a'],
    ])).toEqual([
      { type: 'down', keycodes: [deserialize('KC_LGUI')] },
      { type: 'tap', keycodes: [deserialize('KC_C')] },
      { type: 'up', keycodes: [deserialize('KC_LGUI')] },
      { type: 'text', text: 'a' },
    ])
  })

  it('takes a modifier whose only companion is not recorded as pressed alone', () => {
    expect(play([['down', 'Shift'], ['down', '!', 'Digit1'], ['up', '!', 'Digit1'], ['up', 'Shift']]))
      .toEqual([tap('KC_LSHIFT')])
  })
})
