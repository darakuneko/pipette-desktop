// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { describe, expect, it, vi } from 'vitest'
import { act, fireEvent, render, screen } from '@testing-library/react'
import { McpApprovalModal } from '../McpApprovalModal'
import { requestMcpApproval, type McpApprovalRequest } from '../approval-store'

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
async function ask(request: McpApprovalRequest = REQUEST): Promise<{ answer: Promise<boolean> }> {
  let answer!: Promise<boolean>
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
    await expect(answer).resolves.toBe(true)
    expect(screen.queryByTestId('mcp-approval-modal')).toBeNull()
  })

  it.each(['mcp-approval-reject', 'mcp-approval-close', 'mcp-approval-backdrop'])('rejects with %s', async (testid) => {
    render(<McpApprovalModal />)
    const { answer } = await ask({ ...REQUEST, backup: false })
    expect(screen.queryByTestId('mcp-approval-backup-note')).toBeNull()
    fireEvent.click(screen.getByTestId(testid))
    await expect(answer).resolves.toBe(false)
  })

  it('rejects the waiting write when it goes away', async () => {
    const { unmount } = render(<McpApprovalModal />)
    const { answer } = await ask()
    unmount()
    await expect(answer).resolves.toBe(false)
  })
})
