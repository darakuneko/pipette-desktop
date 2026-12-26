// SPDX-License-Identifier: GPL-2.0-or-later

import { useMcpBridgeHost } from '../mcp/use-mcp-bridge-host'
import type { McpKeyboardSource } from '../mcp/tools/context'
import { useAppConfig } from './useAppConfig'
import { useStartupNotification } from './useStartupNotification'
import { useUpdateCheck } from './useUpdateCheck'

/** The two modals a launch may bring up, in order: the startup notices,
 *  then the update, once the notices are done. Also starts answering the
 *  MCP bridge's requests, which must last the whole run: App calls this
 *  before its disconnected view returns, and passes the keyboard the MCP
 *  tools read. */
export function useStartupPrompts(mcpSource: McpKeyboardSource) {
  const { config } = useAppConfig()
  // Unset, also while the config is still loading, means the user is asked.
  useMcpBridgeHost(mcpSource, config.mcpAutoApprove === true)
  const startupNotification = useStartupNotification()
  const updateCheck = useUpdateCheck(startupNotification)
  return { startupNotification, updateCheck }
}
