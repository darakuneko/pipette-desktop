// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { act, fireEvent, render, screen } from '@testing-library/react'
import { McpApprovalModal } from '../McpApprovalModal'
import { UpwardSelect } from '../../components/UpwardSelect'
import {
  endMcpApproval,
  requestMcpApproval,
  type McpApprovalOutcome,
  type McpApprovalRequest,
} from '../approval-store'

// The two settings the modal reads and writes, as AppConfigProvider holds
// them: a set re-renders the readers.
const appConfig = vi.hoisted(() => {
  const listeners = new Set<() => void>()
  let config: Record<string, unknown> = {}
  return {
    get: () => config,
    subscribe: (listener: () => void) => {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    reset: (next: Record<string, unknown> = {}) => {
      config = next
    },
    set: vi.fn((key: string, value: unknown) => {
      config = { ...config, [key]: value }
      for (const listener of listeners) listener()
    }),
  }
})

vi.mock('../../hooks/useAppConfig', async () => {
  const { useSyncExternalStore } = await import('react')
  return {
    useAppConfig: () => ({ config: useSyncExternalStore(appConfig.subscribe, appConfig.get), set: appConfig.set }),
  }
})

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
  beforeEach(() => {
    appConfig.reset()
    appConfig.set.mockClear()
  })

  afterEach(() => {
    act(() => endMcpApproval())
  })

  it('shows nothing while no write waits', () => {
    render(<McpApprovalModal unlockDialogOpen={false} />)
    expect(screen.queryByTestId('mcp-approval-modal')).toBeNull()
  })

  it('lists the changes with the backup note and approves', async () => {
    render(<McpApprovalModal unlockDialogOpen={false} />)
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
    render(<McpApprovalModal unlockDialogOpen={false} />)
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
    render(<McpApprovalModal unlockDialogOpen={false} />)
    const { answer } = await ask()
    fireEvent.keyDown(window, { key: 'Escape' })
    window.removeEventListener('keydown', other)
    await expect(answer).resolves.toBe('rejected')
    expect(other).not.toHaveBeenCalled()
  })

  it('ends a waiting request as superseded or cancelled', async () => {
    render(<McpApprovalModal unlockDialogOpen={false} />)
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
    render(<McpApprovalModal unlockDialogOpen={false} />)
    const { answer } = await ask({ ...REQUEST, backup: false })
    expect(screen.queryByTestId('mcp-approval-backup-note')).toBeNull()
    fireEvent.click(screen.getByTestId(testid))
    await expect(answer).resolves.toBe('rejected')
  })

  it('keeps waiting on a click outside the modal', async () => {
    render(<McpApprovalModal unlockDialogOpen={false} />)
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
    render(<McpApprovalModal unlockDialogOpen={false} />)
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
        <McpApprovalModal unlockDialogOpen={false} />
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
    const { unmount } = render(<McpApprovalModal unlockDialogOpen={false} />)
    const { answer } = await ask()
    unmount()
    await expect(answer).resolves.toBe('disconnected')
  })

  it('approves and turns auto-approve on with the auto button', async () => {
    render(<McpApprovalModal unlockDialogOpen={false} />)
    const { answer } = await ask()
    fireEvent.click(screen.getByTestId('mcp-approval-auto'))
    await expect(answer).resolves.toBe('approved')
    expect(appConfig.set).toHaveBeenCalledWith('mcpAutoApprove', true)
    expect(screen.getByTestId('mcp-approval-auto')).toBeDisabled()
    expect(screen.getByTestId('mcp-approval-hide-auto')).toBeDisabled()
  })

  it('saves the hide checkbox at once and takes the button away from the next request', async () => {
    render(<McpApprovalModal unlockDialogOpen={false} />)
    const first = await ask()
    const checkbox = screen.getByRole('checkbox', { name: 'mcp.approval.hideAuto' })
    expect(checkbox).not.toBeChecked()
    fireEvent.click(checkbox)
    expect(appConfig.set).toHaveBeenLastCalledWith('mcpHideAutoApproveButton', true)
    expect(checkbox).toBeChecked()
    expect(screen.getByTestId('mcp-approval-auto')).toBeEnabled()
    fireEvent.click(checkbox)
    expect(appConfig.set).toHaveBeenLastCalledWith('mcpHideAutoApproveButton', false)
    expect(checkbox).not.toBeChecked()
    fireEvent.click(checkbox)
    fireEvent.click(screen.getByTestId('mcp-approval-reject'))
    await expect(first.answer).resolves.toBe('rejected')
    await ask()
    expect(screen.queryByTestId('mcp-approval-auto')).toBeNull()
    expect(screen.queryByTestId('mcp-approval-hide-auto')).toBeNull()
    expect(screen.getByTestId('mcp-approval-approve')).toBeEnabled()
  })

  it('reads the hide setting again for a request that replaces another', async () => {
    render(<McpApprovalModal unlockDialogOpen={false} />)
    await ask()
    fireEvent.click(screen.getByTestId('mcp-approval-hide-auto'))
    await ask()
    expect(screen.queryByTestId('mcp-approval-auto')).toBeNull()
    expect(screen.queryByTestId('mcp-approval-hide-auto')).toBeNull()
  })

  it('shows an auto-approved request as applying, with nothing to answer', async () => {
    render(<McpApprovalModal unlockDialogOpen={false} />)
    await act(async () => {
      await requestMcpApproval(REQUEST, undefined, true)
    })
    expect(screen.getByText('mcp.approval.autoTitle')).toBeInTheDocument()
    expect(screen.getByText('mcp.approval.autoDescription')).toBeInTheDocument()
    expect(screen.queryByText('mcp.approval.title')).toBeNull()
    expect(screen.queryByText('mcp.approval.description')).toBeNull()
    expect(screen.getByText('KC_Z')).toBeInTheDocument()
    expect(screen.getByTestId('mcp-approval-applying')).toBeInTheDocument()
    for (const testid of ['mcp-approval-approve', 'mcp-approval-reject', 'mcp-approval-close', 'mcp-approval-auto', 'mcp-approval-hide-auto']) {
      expect(screen.queryByTestId(testid)).toBeNull()
    }
    expect(screen.getByTestId('mcp-approval-backdrop')).toHaveClass('z-60')
  })

  it('stays above the other modals, and drops below the unlock dialog only while applying', async () => {
    const { rerender } = render(<McpApprovalModal unlockDialogOpen />)
    const backdrop = () => screen.getByTestId('mcp-approval-backdrop')
    await ask()
    expect(backdrop()).toHaveClass('z-60')
    fireEvent.click(screen.getByTestId('mcp-approval-approve'))
    expect(backdrop()).toHaveClass('z-40')
    rerender(<McpApprovalModal unlockDialogOpen={false} />)
    expect(backdrop()).toHaveClass('z-60')
  })

  it('shows the window whenever the unlock dialog opens while applying', async () => {
    const windowShow = vi.fn(async () => true)
    Object.defineProperty(window, 'vialAPI', { value: { windowShow }, configurable: true, writable: true })
    const { rerender } = render(<McpApprovalModal unlockDialogOpen={false} />)
    await act(async () => { await requestMcpApproval(REQUEST, undefined, true) })
    expect(windowShow).not.toHaveBeenCalled()
    rerender(<McpApprovalModal unlockDialogOpen />)
    expect(windowShow).toHaveBeenCalledTimes(1)
  })

  it('keeps key presses from the page underneath only while applying', async () => {
    const onKeyDown = vi.fn()
    render(<><input data-testid="under" onKeyDown={onKeyDown} /><McpApprovalModal unlockDialogOpen={false} /></>)
    const onCapture = vi.fn()
    window.addEventListener('keydown', onCapture, true)
    await act(async () => { await requestMcpApproval(REQUEST, undefined, true) })
    expect(fireEvent.keyDown(screen.getByTestId('under'), { key: 'Enter' })).toBe(false)
    expect(onKeyDown).not.toHaveBeenCalled()
    expect(onCapture).not.toHaveBeenCalled()
    window.removeEventListener('keydown', onCapture, true)
    act(() => endMcpApproval())
    fireEvent.keyDown(screen.getByTestId('under'), { key: 'Enter' })
    expect(onKeyDown).toHaveBeenCalledTimes(1)
  })
})
