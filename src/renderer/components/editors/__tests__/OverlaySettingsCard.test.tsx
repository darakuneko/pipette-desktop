// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { describe, it, expect, vi } from 'vitest'
import { render, screen, fireEvent } from '@testing-library/react'
import { OverlaySettingsCard } from '../OverlaySettingsCard'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string) => {
      const map: Record<string, string> = {
        'common.on': 'On',
        'common.off': 'Off',
        'common.edit': 'Edit',
      }
      return map[key] ?? key
    },
  }),
}))

function renderCard(on: boolean) {
  const renderModal = vi.fn((open: boolean, onClose: () => void) => (
    open ? <button type="button" data-testid="fake-modal" onClick={onClose}>close</button> : null
  ))
  const view = render(<OverlaySettingsCard label="Thing" on={on} testId="card" renderModal={renderModal} />)
  return { renderModal, ...view }
}

describe('OverlaySettingsCard', () => {
  it('shows the label, the state and the Edit button under the test-id prefix', () => {
    const { rerender, renderModal } = renderCard(true)
    expect(screen.getByTestId('card-row')).toHaveTextContent('Thing')
    const status = screen.getByTestId('card-status')
    expect(status).toHaveTextContent('On')
    expect(status.className).toContain('text-accent')
    expect(screen.getByTestId('card-edit')).toHaveTextContent('Edit')
    // The state sits with Edit, so the label is the only part that gives way.
    expect(screen.getByTestId('card-edit').parentElement).toBe(status.parentElement)
    expect(status.parentElement?.className).toContain('shrink-0')
    rerender(<OverlaySettingsCard label="Thing" on={false} testId="card" renderModal={renderModal} />)
    expect(status).toHaveTextContent('Off')
    expect(status.className).toContain('text-content-muted')
  })

  it('opens the modal from Edit and closes it through the given onClose', () => {
    const { renderModal } = renderCard(false)
    expect(renderModal).toHaveBeenLastCalledWith(false, expect.any(Function))
    expect(screen.queryByTestId('fake-modal')).not.toBeInTheDocument()
    fireEvent.click(screen.getByTestId('card-edit'))
    expect(renderModal).toHaveBeenLastCalledWith(true, expect.any(Function))
    fireEvent.click(screen.getByTestId('fake-modal'))
    expect(screen.queryByTestId('fake-modal')).not.toBeInTheDocument()
  })

  it('calls onEdit from Edit when the card has no modal', () => {
    const onEdit = vi.fn()
    render(<OverlaySettingsCard label="Thing" on testId="card" onEdit={onEdit} />)
    expect(screen.getByTestId('card-status')).toHaveTextContent('On')
    fireEvent.click(screen.getByTestId('card-edit'))
    expect(onEdit).toHaveBeenCalledTimes(1)
    expect(onEdit).toHaveBeenCalledWith()
  })
})
