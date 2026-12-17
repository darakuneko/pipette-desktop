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
        'editor.viewMatrix.wires': 'Wires',
        'editor.viewMatrix.done': 'Done',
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
    onToggle: vi.fn(),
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

describe('ViewMatrixPanel — top row (Wires switch + Done)', () => {
  it('labels the row Wires instead of View Matrix, with the switch before Done', () => {
    renderPanel()
    const toggle = screen.getByRole('switch', { name: 'Wires' })
    const done = screen.getByTestId('view-matrix-mode-toggle')
    // The switch sits in its tooltip's wrapper (`Tooltip.tsx`).
    const toggleWrapper = toggle.parentElement as HTMLElement
    const row = toggleWrapper.parentElement as HTMLElement
    expect(row).toBe(done.parentElement)
    expect(row.firstElementChild).toHaveTextContent('Wires')
    expect(row.textContent).not.toContain('View Matrix')
    expect(row.children[1]).toBe(toggleWrapper)
    expect(row.children[2]).toBe(done)
    expect(toggle).toHaveAttribute('data-testid', 'view-matrix-wires-toggle')
  })

  it('reflects the Wires state in aria-checked and the track colour', () => {
    renderPanel({ wires: true })
    const toggle = screen.getByTestId('view-matrix-wires-toggle')
    expect(toggle).toHaveAttribute('aria-checked', 'true')
    expect(toggle.className).toContain('bg-accent')
  })

  it('sends true when Wires is off', () => {
    const off = renderPanel({ wires: false })
    fireEvent.click(screen.getByTestId('view-matrix-wires-toggle'))
    expect(off.onWiresChange).toHaveBeenCalledWith(true)
    expect(off.onToggle).not.toHaveBeenCalled()
  })

  it('sends false when Wires is on', () => {
    const on = renderPanel({ wires: true })
    fireEvent.click(screen.getByTestId('view-matrix-wires-toggle'))
    expect(on.onWiresChange).toHaveBeenCalledWith(false)
  })

  it('keeps a long label on one line: the label truncates, switch and Done keep their size', () => {
    renderPanel()
    const toggleWrapper = screen.getByTestId('view-matrix-wires-toggle').parentElement as HTMLElement
    const label = toggleWrapper.parentElement?.firstElementChild as HTMLElement
    expect(label.className).toContain('min-w-0')
    expect(label.className).toContain('truncate')
    expect(toggleWrapper.className).toContain('shrink-0')
    expect(screen.getByTestId('view-matrix-mode-toggle').className).toContain('shrink-0')
  })

  it('names the switch in a tooltip, for a label too long to show', () => {
    renderPanel()
    const toggle = screen.getByTestId('view-matrix-wires-toggle')
    fireEvent.mouseEnter(toggle.parentElement as HTMLElement)
    expect(screen.getAllByText('Wires').length).toBeGreaterThan(1)
  })

  it('Done exits the mode without touching Wires', () => {
    const props = renderPanel()
    fireEvent.click(screen.getByTestId('view-matrix-mode-toggle'))
    expect(props.onToggle).toHaveBeenCalledTimes(1)
    expect(props.onWiresChange).not.toHaveBeenCalled()
  })
})
