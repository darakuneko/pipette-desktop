// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { describe, it, expect, vi } from 'vitest'
import { render, screen, fireEvent } from '@testing-library/react'
import { ViewMatrixPanel, type ViewMatrixPanelProps } from '../ViewMatrixPanel'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string) => {
      const map: Record<string, string> = {
        'editor.viewMatrix.label': 'View Matrix',
        'editor.viewMatrix.wires': 'View Wires',
        'editor.viewMatrix.rowLabel': 'Row',
        'editor.viewMatrix.colLabel': 'Col',
        'editor.viewMatrix.blankOption': '—',
        'common.reset': 'Reset',
        'common.confirmReset': 'Reset?',
        'common.cancel': 'Cancel',
      }
      return map[key] ?? key
    },
  }),
}))

function renderPanel(overrides: Partial<ViewMatrixPanelProps> = {}) {
  const props: ViewMatrixPanelProps = {
    onReset: vi.fn(),
    wires: false,
    onWiresChange: vi.fn(),
    selectionCount: 0,
    effectiveRow: 0,
    effectiveCol: 0,
    matrixRows: 4,
    matrixCols: 4,
    onAxisChange: vi.fn(),
    ...overrides,
  }
  render(<ViewMatrixPanel {...props} />)
  return props
}

describe('ViewMatrixPanel — footer row', () => {
  it('lays View Wires, Row, Col and Reset out in one row, in that order, with no Done', () => {
    renderPanel()
    const row = screen.getByTestId('view-matrix-panel')
    const order = [
      screen.getByRole('button', { name: 'View Wires' }),
      screen.getByTestId('view-matrix-row-select'),
      screen.getByTestId('view-matrix-col-select'),
      screen.getByTestId('view-matrix-reset-button'),
    ]
    for (const el of order) expect(row.contains(el)).toBe(true)
    for (let i = 1; i < order.length; i++) {
      expect(order[i - 1].compareDocumentPosition(order[i]) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
    }
    expect(screen.getByTestId('view-matrix-reset-button').closest('.ml-auto')).not.toBeNull()
    expect(row.className).toContain('flex')
    expect(row.className).not.toContain('flex-col')
    expect(screen.queryByTestId('view-matrix-mode-toggle')).not.toBeInTheDocument()
    expect(screen.queryByText('Done')).not.toBeInTheDocument()
  })

  it('makes View Wires one labelled button, not a switch', () => {
    renderPanel()
    const toggle = screen.getByTestId('view-matrix-wires-toggle')
    expect(toggle.tagName).toBe('BUTTON')
    expect(toggle).toHaveTextContent('View Wires')
    expect(toggle).not.toHaveAttribute('role')
    expect(screen.queryByRole('switch')).not.toBeInTheDocument()
    expect(screen.getAllByText('View Wires')).toHaveLength(1)
  })

  it('shows Wires off as the plain button and aria-pressed false', () => {
    renderPanel({ wires: false })
    const toggle = screen.getByTestId('view-matrix-wires-toggle')
    expect(toggle).toHaveAttribute('aria-pressed', 'false')
    expect(toggle.className).toContain('border-edge')
    expect(toggle.className).not.toContain('text-accent')
  })

  it('shows Wires on in the accent colours and aria-pressed true', () => {
    renderPanel({ wires: true })
    const toggle = screen.getByTestId('view-matrix-wires-toggle')
    expect(toggle).toHaveAttribute('aria-pressed', 'true')
    expect(toggle.className).toContain('border-accent')
    expect(toggle.className).toContain('text-accent')
  })

  it('sends true when Wires is off', () => {
    const off = renderPanel({ wires: false })
    fireEvent.click(screen.getByTestId('view-matrix-wires-toggle'))
    expect(off.onWiresChange).toHaveBeenCalledWith(true)
    expect(off.onReset).not.toHaveBeenCalled()
  })

  it('sends false when Wires is on', () => {
    const on = renderPanel({ wires: true })
    fireEvent.click(screen.getByTestId('view-matrix-wires-toggle'))
    expect(on.onWiresChange).toHaveBeenLastCalledWith(false)
  })

  it('resets only after the 2-step confirm, and Cancel leaves the overrides', () => {
    const props = renderPanel()
    fireEvent.click(screen.getByTestId('view-matrix-reset-button'))
    fireEvent.click(screen.getByTestId('view-matrix-reset-cancel-button'))
    expect(props.onReset).not.toHaveBeenCalled()
    fireEvent.click(screen.getByTestId('view-matrix-reset-button'))
    fireEvent.click(screen.getByTestId('view-matrix-reset-confirm-button'))
    expect(props.onReset).toHaveBeenCalledTimes(1)
  })

  describe('Row/Col selects', () => {
    it('are disabled with the blank placeholder when no key is selected', () => {
      renderPanel({ selectionCount: 0 })
      for (const axis of ['row', 'col']) {
        const trigger = screen.getByTestId(`view-matrix-${axis}-select`)
        expect(trigger).toBeDisabled()
        expect(trigger.textContent).toBe('—')
      }
    })

    it('show the blank placeholder, still enabled, with 2+ keys selected', () => {
      renderPanel({ selectionCount: 2, effectiveRow: 3, effectiveCol: 1 })
      const row = screen.getByRole('combobox', { name: 'Row' })
      expect(row).not.toBeDisabled()
      expect(row.textContent).toBe('—')
      expect(screen.getByRole('combobox', { name: 'Col' }).textContent).toBe('—')
    })

    it('show the single selected key\'s values', () => {
      renderPanel({ selectionCount: 1, effectiveRow: 3, effectiveCol: 1 })
      expect(screen.getByRole('combobox', { name: 'Row' }).textContent).toBe('3')
      expect(screen.getByRole('combobox', { name: 'Col' }).textContent).toBe('1')
    })

    it('open a list of 0 .. count - 1 and save the pick at once', () => {
      const props = renderPanel({ selectionCount: 1, matrixRows: 3, matrixCols: 3 })
      fireEvent.click(screen.getByRole('combobox', { name: 'Col' }))
      const list = screen.getByTestId('view-matrix-col-select-listbox')
      expect(Array.from(list.querySelectorAll('[role="option"]')).map((o) => o.textContent)).toEqual(['0', '1', '2'])
      fireEvent.mouseDown(screen.getByRole('option', { name: '2' }))
      expect(props.onAxisChange).toHaveBeenCalledWith('col', 2)
      expect(screen.queryByTestId('view-matrix-col-select-listbox')).not.toBeInTheDocument()
    })
  })
})
