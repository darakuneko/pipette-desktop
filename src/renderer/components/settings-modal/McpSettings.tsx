// SPDX-License-Identifier: GPL-2.0-or-later
// The MCP rows of Settings → Tools: the integration's toggle with the
// bridge's status and, while it is on, auto-approve and the client
// configuration.

import { useTranslation } from 'react-i18next'
import { SettingsToggleRow } from '../editors/modal-controls'
import { useAppConfig } from '../../hooks/useAppConfig'
import { useMcpStatus } from '../../mcp/use-mcp-status'
import { McpClientConfig } from './McpClientConfig'

export function McpSettings() {
  const { t } = useTranslation()
  const appConfig = useAppConfig()
  const mcpEnabled = appConfig.config.mcpEnabled ?? false
  const autoApprove = appConfig.config.mcpAutoApprove === true
  const mcpStatus = useMcpStatus(mcpEnabled)

  return (
    <>
      <SettingsToggleRow
        rowTestId="settings-mcp-row"
        toggleTestId="settings-mcp-toggle"
        label={t('settings.mcpEnabled')}
        description={t('settings.mcpEnabledDescription')}
        detail={mcpEnabled ? (
          mcpStatus?.error ? (
            <span className="block text-danger" data-testid="settings-mcp-status">
              {t('settings.mcpStatusFailed', { error: mcpStatus.error })}
            </span>
          ) : (
            <span className="block" data-testid="settings-mcp-status">
              {mcpStatus?.listening
                ? t('settings.mcpStatusListening', { count: mcpStatus.clients, endpoint: mcpStatus.endpoint })
                : t('settings.mcpStatusStarting')}
            </span>
          )
        ) : undefined}
        on={mcpEnabled}
        onToggle={() => appConfig.set('mcpEnabled', !mcpEnabled)}
      />
      {mcpEnabled && (
        <SettingsToggleRow
          rowTestId="settings-mcp-auto-approve-row"
          toggleTestId="settings-mcp-auto-approve-toggle"
          label={t('settings.mcpAutoApprove')}
          description={t('settings.mcpAutoApproveDescription')}
          on={autoApprove}
          onToggle={() => appConfig.set('mcpAutoApprove', !autoApprove)}
        />
      )}
      {mcpEnabled && mcpStatus !== null && <McpClientConfig status={mcpStatus} />}
    </>
  )
}
