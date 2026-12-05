// SPDX-License-Identifier: GPL-2.0-or-later
// The VialAPI MCP members for the Tauri build: the bridge between the MCP
// sidecar and the page (src-tauri/src/mcp_bridge/mod.rs), with its
// requests as the mcp:request event.

import { IpcChannels } from '../../shared/ipc/channels'
import type { McpBackupResult, McpInstallResult, McpRequest, McpStatus } from '../../shared/types/mcp'
import type { VialAPI } from '../../shared/types/vial-api'
import { call, subscribe, subscribeListening } from '../ipc'

/** Tells the bridge the page listens to its requests. Until then it
 *  answers them "not ready". */
export async function markReady(): Promise<void> {
  await call<void>('mcp_ready')
}

export const mcpApi = {
  mcpRespond: async (id, response) => {
    await call<void>('mcp_respond', { id, ...response })
  },
  mcpStatus: () => call<McpStatus>('mcp_status'),
  mcpInstallSidecar: () => call<McpInstallResult>('mcp_install_sidecar'),
  mcpBackupSave: (uid, json, label) => call<McpBackupResult>('mcp_backup_save', { uid, json, label }),
  mcpBackupList: (uid) => call<McpBackupResult>('mcp_backup_list', { uid }),
  mcpBackupLoad: (uid, id) => call<McpBackupResult>('mcp_backup_load', { uid, id }),
  mcpOnCancel: (callback) => subscribe<{ id: number }>(IpcChannels.MCP_CANCEL, ({ id }) => callback(id)),
  // `mcp_ready` goes only once listening has finished and only while this
  // subscription is still live, so no request is emitted before the
  // listener exists nor to one already removed.
  mcpOnRequest: (callback) => {
    const { unsubscribe, listening } = subscribeListening<McpRequest>(IpcChannels.MCP_REQUEST, callback)
    void listening
      .then((listens) => (listens ? markReady() : undefined))
      .catch((err: unknown) => {
        console.error('[vialAPI shim] failed to mark the MCP bridge ready:', err)
      })
    return unsubscribe
  },
} satisfies Partial<VialAPI>
