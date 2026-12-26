// SPDX-License-Identifier: GPL-2.0-or-later
// The MCP client configuration under the MCP toggle in Settings → Tools:
// the JSON to paste into a client's configuration (the sidecar's path and
// this app's userData directory) with a copy button, and, in an AppImage,
// the button that installs the sidecar to ~/.local/bin first.

import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { BTN_SECONDARY } from '../../constants/ui-tokens'
import type { McpStatus } from '../../../shared/types/mcp'

/** The `mcpServers` entry a client starts the sidecar with. */
export function mcpClientConfig(sidecarPath: string, userData: string): string {
  const config = { mcpServers: { pipette: { command: sidecarPath, args: ['--user-data', userData] } } }
  return JSON.stringify(config, null, 2)
}

/** How long the copy button says the snippet was copied. */
const COPIED_MS = 2000

type InstallState = { kind: 'idle' } | { kind: 'installing' } | { kind: 'installed', path: string } | { kind: 'failed', error: string }

export function McpClientConfig({ status }: { status: McpStatus }) {
  const { t } = useTranslation()
  const [copied, setCopied] = useState(false)
  const [install, setInstall] = useState<InstallState>({ kind: 'idle' })
  // The installed copy is named at once, before the next status poll.
  const sidecarPath = install.kind === 'installed' ? install.path : status.sidecarPath
  const snippet = sidecarPath === null ? null : mcpClientConfig(sidecarPath, status.userData)

  // A changed snippet has not been copied.
  useEffect(() => setCopied(false), [snippet])
  useEffect(() => {
    if (!copied) return
    const timer = setTimeout(() => setCopied(false), COPIED_MS)
    return () => clearTimeout(timer)
  }, [copied])

  const copy = () => {
    if (snippet === null) return
    navigator.clipboard.writeText(snippet).then(
      () => setCopied(true),
      (err: unknown) => console.error('[mcp] failed to copy the client configuration:', err),
    )
  }

  const installSidecar = () => {
    setInstall({ kind: 'installing' })
    window.vialAPI.mcpInstallSidecar().then(
      (result) => setInstall(result.success && result.path !== null
        ? { kind: 'installed', path: result.path }
        : { kind: 'failed', error: result.error ?? '' }),
      (err: unknown) => setInstall({ kind: 'failed', error: String(err) }),
    )
  }

  return (
    <div className="col-span-2 flex flex-col gap-2 rounded-lg border border-edge bg-surface/20 px-4 py-3" data-testid="settings-mcp-client-config">
      <div className="flex items-center justify-between gap-4">
        <div className="flex min-w-0 flex-col gap-0.5">
          <span className="text-sm font-medium text-content-secondary">{t('settings.mcpClientConfig')}</span>
          <span className="text-xs text-content-muted">
            {snippet === null
              ? t(status.canInstallSidecar ? 'settings.mcpInstallFirst' : 'settings.mcpSidecarMissing')
              : t('settings.mcpClientConfigDescription')}
          </span>
        </div>
        <div className="flex shrink-0 items-center gap-2">
          {status.canInstallSidecar && (
            <button
              type="button"
              className={BTN_SECONDARY}
              onClick={installSidecar}
              disabled={install.kind === 'installing'}
              data-testid="settings-mcp-install"
            >
              {t('settings.mcpInstallCommand')}
            </button>
          )}
          {snippet !== null && (
            <button type="button" className={BTN_SECONDARY} onClick={copy} data-testid="settings-mcp-copy">
              {copied ? t('settings.mcpCopied') : t('settings.mcpCopy')}
            </button>
          )}
        </div>
      </div>
      {status.sidecarOutdated && install.kind !== 'installed' && (
        <span className="text-xs text-content-muted" data-testid="settings-mcp-outdated">
          {t('settings.mcpSidecarOutdated')}
        </span>
      )}
      {install.kind === 'installed' && (
        <span className="break-all text-xs text-content-muted" data-testid="settings-mcp-install-result">
          {t('settings.mcpInstalled', { path: install.path })}
        </span>
      )}
      {install.kind === 'failed' && (
        <span className="break-all text-xs text-danger" data-testid="settings-mcp-install-result">
          {t('settings.mcpInstallFailed', { error: install.error })}
        </span>
      )}
      {snippet !== null && (
        <pre className="overflow-x-auto rounded border border-edge bg-surface px-2.5 py-1.5 font-mono text-xs text-content" data-testid="settings-mcp-snippet">
          {snippet}
        </pre>
      )}
    </div>
  )
}
