// SPDX-License-Identifier: GPL-2.0-or-later

import { describe, it, expect } from 'vitest'
import { KEYCODE_CATEGORIES, groupByLayoutRow } from '../categories'
import { KEYCODES, recreateKeyboardKeycodes } from '../../../../shared/keycodes/keycodes'

describe('system tab groups', () => {
  const systemCategory = KEYCODE_CATEGORIES.find((cat) => cat.id === 'system')

  it('orders groups as Mouse, Boot, Joystick, Audio, Haptic, Media Playback, Browser, System Control, Locking Keys, App', () => {
    const groups = systemCategory?.getGroups?.() ?? []
    expect(groups.map((g) => g.labelKey)).toEqual([
      'keycodes.group.mouse',
      'keycodes.group.boot',
      'keycodes.group.joystick',
      'keycodes.group.audio',
      'keycodes.group.haptic',
      'keycodes.group.mediaPlayback',
      'keycodes.group.browser',
      'keycodes.group.systemControl',
      'keycodes.group.lockingKeys',
      'keycodes.group.app',
    ])
  })

  it('renders Mouse+Boot on one row, Joystick alone on the next, and System Control, Locking Keys, App on the same row', () => {
    const groups = systemCategory?.getGroups?.() ?? []
    const rows = groupByLayoutRow(groups)
    const rowLabelKeys = rows.map((row) => row.map((g) => g.labelKey))
    expect(rowLabelKeys).toEqual([
      ['keycodes.group.mouse', 'keycodes.group.boot'],
      ['keycodes.group.joystick'],
      ['keycodes.group.audio', 'keycodes.group.haptic'],
      ['keycodes.group.mediaPlayback', 'keycodes.group.browser'],
      ['keycodes.group.systemControl', 'keycodes.group.lockingKeys', 'keycodes.group.app'],
    ])
  })
})

describe('keycodes offered by the picker', () => {
  // `serialize` finds names only in KEYCODES, so a key missing there shows as a number once assigned.
  it.each([5, 6])('are all in KEYCODES on protocol %i', (vialProtocol) => {
    recreateKeyboardKeycodes({
      vialProtocol,
      layers: 4,
      macroCount: 16,
      tapDanceCount: 4,
      customKeycodes: null,
      midi: 'advanced',
      supportedFeatures: new Set(),
    })
    const known = new Set(KEYCODES)
    for (const category of KEYCODE_CATEGORIES) {
      const grouped = [undefined, 'ansi', 'iso', 'jis'].flatMap((view) =>
        (category.getGroups?.(view) ?? []).flatMap((group) => [...group.keycodes, ...(group.sections ?? []).flat()]))
      const offered = [...new Set([...category.getKeycodes(), ...grouped])]
      expect(offered.length, category.id).toBeGreaterThan(0)
      expect(offered.filter((kc) => !known.has(kc)).map((kc) => kc.qmkId), category.id).toEqual([])
    }
  })
})
