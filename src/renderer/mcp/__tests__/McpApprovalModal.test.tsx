// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { describe, expect, it, vi } from 'vitest'
import { act, fireEvent, render, screen } from '@testing-library/react'
import { McpApprovalModal } from '../McpApprovalModal'
import { UpwardSelect } from '../../components/UpwardSelect'
import { endMcpApproval, requestMcpApproval, type McpApprovalOutcome, type McpApprovalRequest } from '../approval-store'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key, i18n: { language: 'en' } }),
}))

const REQUEST: McpApprovalRequest = {
  tool: 'set_keys',
  keys: [{ layer: 0, row: 1, col: 2, before: 'KC_A', after: 'KC_Z' }],
  sections: [{ title: 'layerNames', changes: [{ label: '1', before: '', after: 'Nav' }] }],
  backup: true,
}

/** Wrapped: an async function returning the answer would wait for it. */
async function ask(request: McpApprovalRequest = REQUEST): Promise<{ answer: Promise<McpApprovalOutcome> }> {
  let answer!: Promise<McpApprovalOutcome>
  await act(async () => {
    answer = requestMcpApproval(request)
  })
  return { answer }
}

describe('McpApprovalModal', () => {
  it('shows nothing while no write waits', () => {
    render(<McpApprovalModal />)
    expect(screen.queryByTestId('mcp-approval-modal')).toBeNull()
  })

  it('lists the changes with the backup note and approves', async () => {
    render(<McpApprovalModal />)
    const { answer } = await ask()
    expect(screen.getByText('KC_A')).toBeInTheDocument()
    expect(screen.getByText('KC_Z')).toBeInTheDocument()
    expect(screen.getByText('mcp.approval.none')).toBeInTheDocument()
    expect(screen.getByTestId('mcp-approval-backup-note')).toHaveTextContent('settings.mcpBackupNote')
    fireEvent.click(screen.getByTestId('mcp-approval-approve'))
    await expect(answer).resolves.toBe('approved')
    // Applying: still open, blocked, until the write ends.
    expect(screen.getByTestId('mcp-approval-applying')).toBeInTheDocument()
    expect(screen.getByTestId('mcp-approval-approve')).toBeDisabled()
    expect(screen.queryByTestId('mcp-approval-close')).toBeNull()
    fireEvent.keyDown(window, { key: 'Escape' })
    expect(screen.getByTestId('mcp-approval-modal')).toBeInTheDocument()
    act(() => endMcpApproval())
    expect(screen.queryByTestId('mcp-approval-modal')).toBeNull()
  })

  it('shows the tapping term caution only on a request that carries it', async () => {
    render(<McpApprovalModal />)
    const { answer } = await ask({ tool: 'set_qmk_setting', sections: [{ title: 'qmkSettings', changes: [{ label: 'Tap-Hold/Tapping Term', before: '200', after: '180' }] }], backup: true, caution: 'tappingTerm' })
    expect(screen.getByTestId('mcp-approval-caution')).toHaveTextContent('mcp.approval.caution.tappingTerm')
    fireEvent.click(screen.getByTestId('mcp-approval-reject'))
    await expect(answer).resolves.toBe('rejected')
    await ask()
    expect(screen.queryByTestId('mcp-approval-caution')).toBeNull()
    fireEvent.click(screen.getByTestId('mcp-approval-reject'))
  })

  it('takes Escape before another modal does', async () => {
    const other = vi.fn()
    window.addEventListener('keydown', other)
    render(<McpApprovalModal />)
    const { answer } = await ask()
    fireEvent.keyDown(window, { key: 'Escape' })
    window.removeEventListener('keydown', other)
    await expect(answer).resolves.toBe('rejected')
    expect(other).not.toHaveBeenCalled()
  })

  it('ends a waiting request as superseded or cancelled', async () => {
    render(<McpApprovalModal />)
    const first = await ask()
    const controller = new AbortController()
    let second!: Promise<McpApprovalOutcome>
    await act(async () => {
      second = requestMcpApproval(REQUEST, controller.signal)
    })
    await expect(first.answer).resolves.toBe('superseded')
    await act(async () => controller.abort())
    await expect(second).resolves.toBe('cancelled')
    expect(screen.queryByTestId('mcp-approval-modal')).toBeNull()
  })

  it.each(['mcp-approval-reject', 'mcp-approval-close'])('rejects with %s', async (testid) => {
    render(<McpApprovalModal />)
    const { answer } = await ask({ ...REQUEST, backup: false })
    expect(screen.queryByTestId('mcp-approval-backup-note')).toBeNull()
    fireEvent.click(screen.getByTestId(testid))
    await expect(answer).resolves.toBe('rejected')
  })

  it('keeps waiting on a click outside the modal', async () => {
    render(<McpApprovalModal />)
    const { answer } = await ask()
    let settled = false
    void answer.then(() => { settled = true })
    fireEvent.click(screen.getByTestId('mcp-approval-backdrop'))
    await act(async () => {})
    expect(settled).toBe(false)
    expect(screen.getByTestId('mcp-approval-modal')).toBeInTheDocument()
    fireEvent.click(screen.getByTestId('mcp-approval-reject'))
    await expect(answer).resolves.toBe('rejected')
  })

  it('keeps its clicks from window listeners of the page underneath', async () => {
    const onWindowClick = vi.fn()
    window.addEventListener('click', onWindowClick)
    render(<McpApprovalModal />)
    const { answer } = await ask()
    fireEvent.click(screen.getByTestId('mcp-approval-backdrop'))
    fireEvent.click(screen.getByTestId('mcp-approval-reject'))
    window.removeEventListener('click', onWindowClick)
    await expect(answer).resolves.toBe('rejected')
    expect(onWindowClick).not.toHaveBeenCalled()
  })

  it('rejects on the first Escape even while a list underneath is open', async () => {
    render(
      <>
        <UpwardSelect value="a" onChange={vi.fn()} options={[{ id: 'a', name: 'A' }, { id: 'b', name: 'B' }]} aria-label="Theme" />
        <McpApprovalModal />
      </>,
    )
    const select = screen.getByRole('combobox', { name: 'Theme' })
    select.focus()
    fireEvent.keyDown(select, { key: 'ArrowDown' })
    expect(select).toHaveAttribute('aria-expanded', 'true')
    const { answer } = await ask()
    fireEvent.keyDown(select, { key: 'Escape' })
    await expect(answer).resolves.toBe('rejected')
  })

  it('rejects the waiting write when it goes away', async () => {
    const { unmount } = render(<McpApprovalModal />)
    const { answer } = await ask()
    unmount()
    await expect(answer).resolves.toBe('disconnected')
  })
})
