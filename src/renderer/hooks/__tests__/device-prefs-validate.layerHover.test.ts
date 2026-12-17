// SPDX-License-Identifier: GPL-2.0-or-later

// The layer hover preview's timing fields as `validateIpcPrefs`
// (`device-prefs-validate.ts`) resolves them: defaults for a missing or
// malformed value, a clamp for one out of range.

import { describe, it, expect } from 'vitest'
import { validateIpcPrefs } from '../device-prefs-validate'

function callValidate(extra: Record<string, unknown>) {
  return validateIpcPrefs(
    { keyboardLayout: 'qwerty', autoAdvance: true, ...extra },
    'qwerty', true, false, 'ansi', 'split', false,
  )
}

describe('validateIpcPrefs — layer hover timing', () => {
  it('defaults to a 300 ms delay, auto-switch off and a 1000 ms switch time', () => {
    expect(callValidate({})).toMatchObject({
      layerHoverPreviewDelayMs: 300, layerHoverAutoSwitch: false, layerHoverAutoSwitchMs: 1000,
    })
  })

  it('keeps values in range', () => {
    expect(callValidate({ layerHoverPreviewDelayMs: 0, layerHoverAutoSwitch: true, layerHoverAutoSwitchMs: 5000 })).toMatchObject({
      layerHoverPreviewDelayMs: 0, layerHoverAutoSwitch: true, layerHoverAutoSwitchMs: 5000,
    })
  })

  it('clamps values out of range', () => {
    expect(callValidate({ layerHoverPreviewDelayMs: 9000, layerHoverAutoSwitchMs: 10 })).toMatchObject({
      layerHoverPreviewDelayMs: 2000, layerHoverAutoSwitchMs: 300,
    })
  })

  it('uses the defaults for values of the wrong type', () => {
    expect(callValidate({ layerHoverPreviewDelayMs: '500', layerHoverAutoSwitch: 'yes', layerHoverAutoSwitchMs: null })).toMatchObject({
      layerHoverPreviewDelayMs: 300, layerHoverAutoSwitch: false, layerHoverAutoSwitchMs: 1000,
    })
  })
})
