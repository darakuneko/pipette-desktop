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
