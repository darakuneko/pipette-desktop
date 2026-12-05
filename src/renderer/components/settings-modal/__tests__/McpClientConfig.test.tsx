// @vitest-environment jsdom
// SPDX-License-Identifier: GPL-2.0-or-later

import { describe, it, expect, vi, beforeEach } from 'vitest'
import { render, screen, fireEvent, waitFor, act } from '@testing-library/react'
import { McpClientConfig, mcpClientConfig } from '../McpClientConfig'
import type { McpStatus } from '../../../../shared/types/mcp'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, opts?: Record<string, unknown>) => (opts ? `${key}:${JSON.stringify(opts)}` : key),
  }),
}))

const USER_DATA = '/home/user/.config/pipette-desktop'

function status(overrides?: Partial<McpStatus>): McpStatus {
  return {
    listening: true,
    error: null,
    clients: 0,
    endpoint: `${USER_DATA}/mcp/pipette.sock`,
    userData: USER_DATA,
    sidecarPath: '/usr/bin/pipette-mcp',
    canInstallSidecar: false,
    sidecarOutdated: false,
    ...overrides,
  }
}

const mockInstall = vi.fn()
const mockWriteText = vi.fn()

beforeEach(() => {
  mockInstall.mockReset()
  mockWriteText.mockReset()
  mockWriteText.mockResolvedValue(undefined)
  Object.defineProperty(window, 'vialAPI', { value: { mcpInstallSidecar: mockInstall }, configurable: true })
  Object.defineProperty(navigator, 'clipboard', { value: { writeText: mockWriteText }, configurable: true })
})

describe('mcpClientConfig', () => {
  it('names the sidecar and the userData directory', () => {
    expect(JSON.parse(mcpClientConfig('/usr/bin/pipette-mcp', USER_DATA))).toEqual({
      mcpServers: { pipette: { command: '/usr/bin/pipette-mcp', args: ['--user-data', USER_DATA] } },
    })
  })
})

describe('McpClientConfig', () => {
  it('shows the snippet and copies it', async () => {
    render(<McpClientConfig status={status()} />)
    const snippet = screen.getByTestId('settings-mcp-snippet').textContent
    expect(snippet).toBe(mcpClientConfig('/usr/bin/pipette-mcp', USER_DATA))
    expect(screen.queryByTestId('settings-mcp-install')).not.toBeInTheDocument()
    fireEvent.click(screen.getByTestId('settings-mcp-copy'))
    expect(mockWriteText).toHaveBeenCalledWith(snippet)
    await waitFor(() => expect(screen.getByTestId('settings-mcp-copy')).toHaveTextContent('settings.mcpCopied'))
  })

  it('says copied for a while, and not for a changed snippet', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true })
    try {
      const { rerender } = render(<McpClientConfig status={status()} />)
      fireEvent.click(screen.getByTestId('settings-mcp-copy'))
      await waitFor(() => expect(screen.getByTestId('settings-mcp-copy')).toHaveTextContent('settings.mcpCopied'))
      rerender(<McpClientConfig status={status({ sidecarPath: '/opt/pipette-mcp' })} />)
      expect(screen.getByTestId('settings-mcp-copy')).toHaveTextContent('settings.mcpCopy')
      fireEvent.click(screen.getByTestId('settings-mcp-copy'))
      await waitFor(() => expect(screen.getByTestId('settings-mcp-copy')).toHaveTextContent('settings.mcpCopied'))
      await act(async () => { vi.advanceTimersByTime(2000) })
      expect(screen.getByTestId('settings-mcp-copy')).not.toHaveTextContent('settings.mcpCopied')
    } finally {
      vi.useRealTimers()
    }
  })

  it('notes an outdated installed command until it is installed again', async () => {
    mockInstall.mockResolvedValue({ success: true, path: '/home/user/.local/bin/pipette-mcp', error: null })
    render(<McpClientConfig status={status({ canInstallSidecar: true, sidecarOutdated: true })} />)
    expect(screen.getByTestId('settings-mcp-outdated')).toHaveTextContent('settings.mcpSidecarOutdated')
    fireEvent.click(screen.getByTestId('settings-mcp-install'))
    await waitFor(() => expect(screen.queryByTestId('settings-mcp-outdated')).not.toBeInTheDocument())
  })

  it('without a sidecar shows no snippet', () => {
    render(<McpClientConfig status={status({ sidecarPath: null })} />)
    expect(screen.queryByTestId('settings-mcp-snippet')).not.toBeInTheDocument()
    expect(screen.queryByTestId('settings-mcp-copy')).not.toBeInTheDocument()
    expect(screen.getByTestId('settings-mcp-client-config')).toHaveTextContent('settings.mcpSidecarMissing')
  })

  it('in an AppImage installs the command and names the installed copy', async () => {
    mockInstall.mockResolvedValue({ success: true, path: '/home/user/.local/bin/pipette-mcp', error: null })
    render(<McpClientConfig status={status({ sidecarPath: null, canInstallSidecar: true })} />)
    expect(screen.getByTestId('settings-mcp-client-config')).toHaveTextContent('settings.mcpInstallFirst')
    fireEvent.click(screen.getByTestId('settings-mcp-install'))
    await waitFor(() => expect(screen.getByTestId('settings-mcp-snippet')).toHaveTextContent('/home/user/.local/bin/pipette-mcp'))
    expect(mockInstall).toHaveBeenCalledTimes(1)
    expect(screen.getByTestId('settings-mcp-install-result')).toHaveTextContent('settings.mcpInstalled')
  })

  it('shows why the install failed', async () => {
    mockInstall.mockResolvedValue({ success: false, path: null, error: 'read-only file system' })
    render(<McpClientConfig status={status({ sidecarPath: null, canInstallSidecar: true })} />)
    fireEvent.click(screen.getByTestId('settings-mcp-install'))
    await waitFor(() => expect(screen.getByTestId('settings-mcp-install-result')).toHaveTextContent('read-only file system'))
    expect(screen.queryByTestId('settings-mcp-snippet')).not.toBeInTheDocument()
  })
})
