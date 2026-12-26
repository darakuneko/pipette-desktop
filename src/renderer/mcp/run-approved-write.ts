// SPDX-License-Identifier: GPL-2.0-or-later
// The steps every MCP write takes: show what changes and wait for the
// user's approval (auto-approve answers it at once), check nothing moved
// meanwhile, unlock when needed, check again, save a backup, write, and
// report. The approval modal stays open (applying) from the approval until
// the write ends, so the window cannot be used meanwhile.
//
// The "before" fingerprint the tool read when it was called is compared
// with a fresh read when the write's turn comes, after the approval and
// after the unlock; a difference refuses the write. An earlier queued write
// or an edit in the window can change those values, and the request would
// then show a stale "before" or report no change against it. A write whose
// request lists nothing returns { changed: false } without asking.
//
// Writes run one at a time on the page too. Each has PAGE_DEADLINE_MS from
// the moment it arrives, and stops when the bridge cancels it
// (context.signal). Cancellation is honoured until the write starts: it is
// checked after every await up to the call of `write`. A started write runs
// to completion (a half-applied restore is worse than a late one) and its
// result is reported if the bridge still waits. The deadline is a minute
// under the bridge's five minutes (pipette_mcp_wire::ToolKind::timeout) so a
// write started just before it still answers in time: a full restore of the
// virtual keyboard, its unlock included, takes about ten seconds, and the
// margin leaves room for a slower real keyboard.

import type { McpApprovalOutcome, McpApprovalRequest } from './approval-store'
import { waitForMcpUnlock } from './unlock-gate'
import type { McpKeyboardActions, McpToolContext, McpWriter } from './tools/context'

export const PAGE_DEADLINE_MS = 4 * 60 * 1000

export const REJECTED = 'rejected by the user'
export const SUPERSEDED = 'replaced by a newer request before the user answered'
export const DISCONNECTED = 'the keyboard was disconnected before the user answered'
export const CANCELLED = 'cancelled: the client stopped waiting or the time ran out; nothing was written'
export const STALE = 'the values changed after the request was made; nothing was written. Read them again and retry'
export const SWITCHED = 'the keyboard shown in Pipette changed while the write waited; nothing was written'

const OUTCOME_ERRORS: Readonly<Record<Exclude<McpApprovalOutcome, 'approved'>, string>> = {
  rejected: REJECTED,
  superseded: SUPERSEDED,
  disconnected: DISCONNECTED,
  cancelled: CANCELLED,
}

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
  /** The "before" the request was built from, read when the tool was
   *  called. */
  before: string
  /** Whether the write needs the keyboard unlocked first. */
  needsUnlock: () => boolean
  /** Writes; `proceed` turns false once the keyboard switched, and a write
   *  of many parts checks it between them. */
  write: (proceed: () => boolean) => Promise<void>
  /** What the tool returns besides `changed` and `backupId`. */
  summary: Record<string, unknown>
  /** Whether the write changes keycodes the keymap editor's undo history
   *  holds. Its undo writes an entry's old value without reading the
   *  keyboard, so the history is dropped when such a write ends, also when
   *  it throws: a failed write may still have reached the keyboard. */
  clearsKeymapHistory?: boolean
}

let queue: Promise<unknown> = Promise.resolve()

/** Runs `task` after every write queued before it has finished and been
 *  rendered (McpToolContext.rendered), with a signal that
 *  aborts at PAGE_DEADLINE_MS from now or when the bridge cancels the
 *  request (context.signal). */
export function runSerializedWrite<T>(context: McpToolContext, task: (signal: AbortSignal) => Promise<T>): Promise<T> {
  const controller = new AbortController()
  const deadline = setTimeout(() => controller.abort(), PAGE_DEADLINE_MS)
  const cancel = () => controller.abort()
  const outer = context.signal
  if (outer?.aborted) controller.abort()
  else outer?.addEventListener('abort', cancel, { once: true })
  const run = queue.then(() => task(controller.signal)).finally(() => {
    clearTimeout(deadline)
    outer?.removeEventListener('abort', cancel)
  })
  // The next write starts once the page has rendered this one, so its reads
  // of context.keyboard() see what this one wrote.
  const settled = () => context.rendered?.()
  queue = run.then(settled, settled).catch(() => undefined)
  return run
}

export function runApprovedWrite(write: ApprovedWrite): Promise<Record<string, unknown>> {
  return runSerializedWrite(write.context, (signal) => runOne(write, signal))
}

function shownUid(context: McpToolContext): string | null {
  return context.keyboard()?.state.uid ?? null
}

/** Whether the keyboard is in the middle of an unlock. The firmware then
 *  ignores every write and echoes it back, which looks like a success. The
 *  state's own unlock status is not refreshed when an unlock starts. */
async function unlockInProgress(context: McpToolContext): Promise<boolean> {
  // A VIA-only keyboard has no unlock.
  if ((context.keyboard()?.state.vialProtocol ?? -1) < 0) return false
  const status = await window.vialAPI.getUnlockStatus()
  return status.inProgress && !status.unlocked
}

async function runOne(write: ApprovedWrite, signal: AbortSignal): Promise<Record<string, unknown>> {
  const { context, writer, actions, uid, request } = write
  const throwIfCancelled = () => {
    if (signal.aborted) throw new Error(CANCELLED)
  }
  const checkShown = () => {
    throwIfCancelled()
    if (shownUid(context) !== uid) throw new Error(SWITCHED)
  }
  const checkUnchanged = async () => {
    checkShown()
    const current = await write.readBefore()
    // The read may wait (settings over IPC): a switch or a cancel meanwhile
    // is reported as such, not as a change of the values.
    checkShown()
    if (current !== write.before) throw new Error(STALE)
  }
  // A macro save made in the window shows in the state only once it has
  // finished and rendered. Without waiting, the check would compare the old
  // macros with themselves, and the write or its backup would lose the save.
  // Another save may be queued meanwhile, so it asks again after each.
  for (let saves = actions.pendingMacroWrites(); saves; saves = actions.pendingMacroWrites()) {
    await saves
    await context.rendered?.()
  }
  await checkUnchanged()
  if (!write.hasChanges) return { changed: false }
  const outcome = await writer.approve(request, signal)
  if (outcome !== 'approved') throw new Error(OUTCOME_ERRORS[outcome])
  try {
    await checkUnchanged()
    if (write.needsUnlock() || await unlockInProgress(context)) {
      await waitForMcpUnlock({ actions, signal, stillShown: () => shownUid(context) === uid })
    }
    await checkUnchanged()
    let backupId: string | null = null
    if (request.backup) {
      const json = JSON.stringify(actions.serialize())
      const saved = await window.vialAPI.mcpBackupSave(uid, json, `MCP: ${request.tool}`)
      if (!saved.success || !saved.entry) throw new Error(`the backup could not be saved (${saved.error ?? 'unknown error'}); nothing was written`)
      backupId = saved.entry.id
      await checkUnchanged()
    }
    throwIfCancelled()
    try {
      await write.write(() => shownUid(context) === uid)
    } finally {
      if (write.clearsKeymapHistory) writer.clearKeymapHistory()
    }
    return { changed: true, ...write.summary, ...(backupId ? { backupId } : {}) }
  } finally {
    writer.endApproval()
  }
}
