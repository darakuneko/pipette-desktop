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
  it('colours Edit while on and keeps the state for screen readers only', () => {
    const { rerender, renderModal } = renderCard(true)
    expect(screen.getByTestId('card-row')).toHaveTextContent('Thing')
    const edit = screen.getByTestId('card-edit')
    const status = screen.getByTestId('card-status')
    expect(edit).toHaveTextContent('Edit')
    expect(edit.className).toContain('text-accent')
    expect(edit.className).toContain('shrink-0')
    expect(status).toHaveTextContent('On')
    expect(status.className).toContain('sr-only')
    expect(edit).toContainElement(status)
    rerender(<OverlaySettingsCard label="Thing" on={false} testId="card" renderModal={renderModal} />)
    expect(edit.className).not.toContain('text-accent')
    expect(status).toHaveTextContent('Off')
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
