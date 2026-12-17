// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { describe, it, expect, vi } from 'vitest'
import { render, screen, fireEvent } from '@testing-library/react'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, opts?: Record<string, unknown>) => (key === 'editor.keymap.layerN' ? `Layer ${String(opts?.n ?? '')}` : key),
  }),
}))

import { LayerListPanel } from '../LayerListPanel'

function setup(overrides: Partial<Parameters<typeof LayerListPanel>[0]> = {}) {
  const onLayerHover = vi.fn()
  const onLayerHoverEnd = vi.fn()
  const onLayerChange = vi.fn()
  const view = render(
    <LayerListPanel
      layers={3} currentLayer={0} onLayerChange={onLayerChange} onSetLayerName={vi.fn()}
      onLayerHover={onLayerHover} onLayerHoverEnd={onLayerHoverEnd} {...overrides}
    />,
  )
  return { ...view, onLayerHover, onLayerHoverEnd, onLayerChange }
}

/** The element wrapping every layer row (the list area). */
function listArea(): HTMLElement {
  const parent = screen.getByTestId('layer-panel-layer-0').parentElement
  if (!parent) throw new Error('no list area')
  return parent
}

describe('LayerListPanel — layer hover', () => {
  it('reports the hovered number button', () => {
    const { onLayerHover } = setup()
    fireEvent.mouseEnter(screen.getByTestId('layer-panel-layer-num-2'))
    expect(onLayerHover).toHaveBeenCalledWith(2)
    fireEvent.mouseEnter(screen.getByTestId('layer-panel-layer-num-1'))
    expect(onLayerHover).toHaveBeenLastCalledWith(1)
  })

  it('leaving a number button alone does not end the hover', () => {
    const { onLayerHoverEnd } = setup()
    fireEvent.mouseEnter(screen.getByTestId('layer-panel-layer-num-2'))
    fireEvent.mouseLeave(screen.getByTestId('layer-panel-layer-num-2'), { relatedTarget: listArea() })
    expect(onLayerHoverEnd).not.toHaveBeenCalled()
  })

  it('leaving the list area ends the hover', () => {
    const { onLayerHoverEnd } = setup()
    fireEvent.mouseEnter(screen.getByTestId('layer-panel-layer-num-2'))
    fireEvent.mouseLeave(listArea())
    expect(onLayerHoverEnd).toHaveBeenCalled()
  })

  it('entering a name box ends the hover and does not start one', () => {
    const { onLayerHover, onLayerHoverEnd } = setup()
    fireEvent.mouseEnter(screen.getByTestId('layer-panel-layer-name-box-1'))
    expect(onLayerHoverEnd).toHaveBeenCalled()
    expect(onLayerHover).not.toHaveBeenCalled()
  })

  it('starting a rename ends the hover, and no number starts one while editing', () => {
    const { onLayerHover, onLayerHoverEnd } = setup()
    fireEvent.click(screen.getByTestId('layer-panel-layer-name-box-1'))
    expect(screen.getByTestId('layer-panel-layer-name-input-1')).toBeInTheDocument()
    expect(onLayerHoverEnd).toHaveBeenCalled()

    fireEvent.mouseEnter(screen.getByTestId('layer-panel-layer-num-2'))
    expect(onLayerHover).not.toHaveBeenCalled()

    fireEvent.keyDown(screen.getByTestId('layer-panel-layer-name-input-1'), { key: 'Escape' })
    fireEvent.mouseEnter(screen.getByTestId('layer-panel-layer-num-2'))
    expect(onLayerHover).toHaveBeenCalledWith(2)
  })

  it('clicking a number still switches layers', () => {
    const { onLayerChange } = setup()
    fireEvent.mouseEnter(screen.getByTestId('layer-panel-layer-num-1'))
    fireEvent.click(screen.getByTestId('layer-panel-layer-num-1'))
    expect(onLayerChange).toHaveBeenCalledWith(1)
  })

  it('ends the hover on unmount', () => {
    const { onLayerHoverEnd, unmount } = setup()
    fireEvent.mouseEnter(screen.getByTestId('layer-panel-layer-num-1'))
    onLayerHoverEnd.mockClear()
    unmount()
    expect(onLayerHoverEnd).toHaveBeenCalledTimes(1)
  })

  it('works without hover callbacks', () => {
    setup({ onLayerHover: undefined, onLayerHoverEnd: undefined })
    fireEvent.mouseEnter(screen.getByTestId('layer-panel-layer-num-1'))
    fireEvent.mouseLeave(listArea())
  })
})
