// SPDX-License-Identifier: GPL-2.0-or-later
// Waits for the user to unlock the keyboard through the app's unlock
// dialog (the boot guard's, registered by App), for an MCP write. The
// wait ends with an error when the dialog is cancelled, when `signal`
// aborts (the client stopped waiting or the write's time ran out), or when
// the keyboard goes away. The last two reject useKeyboard's pending unlock,
// so no later write inherits it, and close the dialog: AppModals listens
// for MCP_UNLOCK_CLOSE_EVENT and closes it as its own disconnect path does.

import type { McpKeyboardActions } from './tools/context'

export const MCP_UNLOCK_CLOSE_EVENT = 'pipette:mcp-unlock-close'
const CONNECTION_POLL_MS = 500

export interface UnlockWait {
  actions: McpKeyboardActions
  /** False once the keyboard the write is for is no longer the one whose
   *  keymap Pipette is showing. */
  stillShown: () => boolean
  signal: AbortSignal
}

export async function waitForMcpUnlock({ actions, stillShown, signal }: UnlockWait): Promise<void> {
  const unlocked = actions.waitForUnlock()
  actions.requestUnlock()
  let poll: ReturnType<typeof setInterval> | undefined
  let onAbort: (() => void) | undefined
  const stop = new Promise<never>((_, reject) => {
    const fail = (message: string) => {
      reject(new Error(message))
      actions.rejectPendingUnlock()
      window.dispatchEvent(new Event(MCP_UNLOCK_CLOSE_EVENT))
    }
    onAbort = () => fail('the unlock was cancelled: the client stopped waiting or the time ran out')
    if (signal.aborted) onAbort()
    else signal.addEventListener('abort', onAbort, { once: true })
    poll = setInterval(() => {
      if (!stillShown()) fail('the keyboard shown in Pipette changed while the write waited for the unlock; nothing was written')
    }, CONNECTION_POLL_MS)
  })
  try {
    await Promise.race([
      unlocked.catch(() => {
        throw new Error('the user cancelled the unlock')
      }),
      stop,
    ])
  } finally {
    clearInterval(poll)
    if (onAbort) signal.removeEventListener('abort', onAbort)
  }
}
