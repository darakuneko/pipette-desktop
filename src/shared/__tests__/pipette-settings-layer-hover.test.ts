// SPDX-License-Identifier: GPL-2.0-or-later

// The layer hover preview's timing fields: the file rules only check their
// type (a value out of range is read as it is), and the clamps the renderer
// applies on read and on save.

import { describe, it, expect } from 'vitest'
import { isValidPatch, normalizePipetteSettings } from '../pipette-settings-normalize'
import { clampMs, LAYER_HOVER_PREVIEW_DELAY_MS, LAYER_HOVER_AUTO_SWITCH_MS } from '../types/pipette-settings'

const clampDelay = (raw: unknown): number => clampMs(raw, LAYER_HOVER_PREVIEW_DELAY_MS)
const clampSwitch = (raw: unknown): number => clampMs(raw, LAYER_HOVER_AUTO_SWITCH_MS)

const BASE = { _rev: 1, keyboardLayout: 'qwerty', autoAdvance: true, layerNames: [] }

describe('pipette settings — layer hover timing fields', () => {
  it('keeps the fields through normalize', () => {
    const out = normalizePipetteSettings({
      ...BASE, layerHoverPreviewDelayMs: 500, layerHoverAutoSwitch: true, layerHoverAutoSwitchMs: 1200,
    })
    expect(out).toMatchObject({ layerHoverPreviewDelayMs: 500, layerHoverAutoSwitch: true, layerHoverAutoSwitchMs: 1200 })
  })

  it('accepts values out of range, so the rest of the file survives', () => {
    const out = normalizePipetteSettings({
      ...BASE, layerHoverPreviewDelayMs: -50, layerHoverAutoSwitchMs: 99999, layerHoverPreview: false,
    })
    expect(out).toMatchObject({ layerHoverPreviewDelayMs: -50, layerHoverAutoSwitchMs: 99999, layerHoverPreview: false })
  })

  it.each([
    ['layerHoverPreviewDelayMs', '300'],
    ['layerHoverAutoSwitch', 'yes'],
    ['layerHoverAutoSwitchMs', true],
  ])('reads %s of the wrong type as absent and refuses it in a patch', (field, value) => {
    expect(normalizePipetteSettings({ ...BASE, [field]: value })).toMatchObject({ ...BASE, [field]: undefined })
    expect(isValidPatch({ [field]: value })).toBe(false)
  })

  it('accepts null as an absent value', () => {
    expect(isValidPatch({ layerHoverPreviewDelayMs: null, layerHoverAutoSwitch: null, layerHoverAutoSwitchMs: null })).toBe(true)
  })
})

describe('layer hover clamps', () => {
  it('clamps the delay into 0..2000 whole ms', () => {
    expect(clampDelay(-1)).toBe(0)
    expect(clampDelay(2001)).toBe(2000)
    expect(clampDelay(450.6)).toBe(451)
    expect(clampDelay(0)).toBe(0)
  })

  it('clamps the auto-switch time into 300..5000 whole ms', () => {
    expect(clampSwitch(0)).toBe(300)
    expect(clampSwitch(6000)).toBe(5000)
    expect(clampSwitch(1234.4)).toBe(1234)
  })

  it.each([undefined, null, 'x', Number.NaN, Number.POSITIVE_INFINITY])('falls back to the default for %s', (raw) => {
    expect(clampDelay(raw)).toBe(LAYER_HOVER_PREVIEW_DELAY_MS.default)
    expect(clampSwitch(raw)).toBe(LAYER_HOVER_AUTO_SWITCH_MS.default)
  })
})
