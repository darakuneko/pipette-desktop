// SPDX-License-Identifier: GPL-2.0-or-later

import { describe, it, expect, vi, afterEach } from 'vitest'
import { registerLayerPanelHover, hoverLayerPanel, endLayerPanelHover } from '../layer-panel-hover'

function makeHandlers() {
  return { onLayerHover: vi.fn(), onHoverEnd: vi.fn() }
}

describe('layer-panel-hover', () => {
  const cleanups: Array<() => void> = []
  afterEach(() => {
    while (cleanups.length > 0) cleanups.pop()?.()
  })

  it('does nothing without a receiver', () => {
    expect(() => {
      hoverLayerPanel(1)
      endLayerPanelHover()
    }).not.toThrow()
  })

  it('routes calls to the registered receiver', () => {
    const h = makeHandlers()
    cleanups.push(registerLayerPanelHover(h))
    hoverLayerPanel(2)
    endLayerPanelHover()
    expect(h.onLayerHover).toHaveBeenCalledWith(2)
    expect(h.onHoverEnd).toHaveBeenCalledTimes(1)
  })

  it('stops routing once unregistered', () => {
    const h = makeHandlers()
    registerLayerPanelHover(h)()
    hoverLayerPanel(1)
    endLayerPanelHover()
    expect(h.onLayerHover).not.toHaveBeenCalled()
    expect(h.onHoverEnd).not.toHaveBeenCalled()
  })

  it('a stale unregister leaves the newer receiver in place', () => {
    const first = makeHandlers()
    const second = makeHandlers()
    const unregisterFirst = registerLayerPanelHover(first)
    cleanups.push(registerLayerPanelHover(second))
    unregisterFirst()
    hoverLayerPanel(3)
    expect(second.onLayerHover).toHaveBeenCalledWith(3)
    expect(first.onLayerHover).not.toHaveBeenCalled()
  })
})
