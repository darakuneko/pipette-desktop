// SPDX-License-Identifier: GPL-2.0-or-later
// The steps every MCP write takes: show what changes and wait for the
// user's approval, check nothing moved meanwhile, save a backup, unlock
// when needed, check the keyboard once more, write, and report.
//
// A write whose request lists nothing returns { changed: false } without
// asking. The "before" fingerprint is read again after the approval (and
// after the unlock): a difference means the user edited the same values in
// the window, and the write is refused rather than applied over that edit.

import type { McpApprovalRequest } from './approval-store'
import { waitForMcpUnlock } from './unlock-gate'
import type { McpKeyboardActions, McpToolContext, McpWriter } from './tools/context'

export const REJECTED = 'rejected by the user'
export const STALE = 'the keyboard changed while the write waited for approval; read it again and retry'
export const SWITCHED = 'the connected keyboard changed while the write waited; nothing was written'

export interface ApprovedWrite {
  context: McpToolContext
  writer: McpWriter
  actions: McpKeyboardActions
  uid: string
  request: McpApprovalRequest
  /** Whether the request lists any change. */
  hasChanges: boolean
  /** The current values the request's "before" side shows, as one
   *  comparable string. */
  readBefore: () => string | Promise<string>
  /** Whether the write needs the keyboard unlocked first. */
  needsUnlock: () => boolean
  write: () => Promise<void>
  /** What the tool returns besides `changed` and `backupId`. */
  summary: Record<string, unknown>
}

function connectedUid(context: McpToolContext): string | null {
  return context.keyboard()?.state.uid ?? null
}

export async function runApprovedWrite(write: ApprovedWrite): Promise<Record<string, unknown>> {
  const { context, writer, actions, uid, request } = write
  if (!write.hasChanges) return { changed: false }
  const before = await write.readBefore()
  if (!(await writer.approve(request))) throw new Error(REJECTED)
  const checkUnchanged = async () => {
    if (connectedUid(context) !== uid) throw new Error(SWITCHED)
    if ((await write.readBefore()) !== before) throw new Error(STALE)
  }
  await checkUnchanged()
  let backupId: string | null = null
  if (request.backup) {
    const json = JSON.stringify(actions.serialize())
    const saved = await window.vialAPI.mcpBackupSave(uid, json, `MCP: ${request.tool}`)
    if (!saved.success || !saved.entry) throw new Error(`the backup could not be saved (${saved.error ?? 'unknown error'}); nothing was written`)
    backupId = saved.entry.id
  }
  if (write.needsUnlock()) {
    await waitForMcpUnlock({ actions, stillConnected: () => connectedUid(context) === uid })
  }
  await checkUnchanged()
  await write.write()
  return { changed: true, ...write.summary, ...(backupId ? { backupId } : {}) }
}
