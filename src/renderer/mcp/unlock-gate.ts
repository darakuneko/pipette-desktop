// SPDX-License-Identifier: GPL-2.0-or-later
// Waits for the user to unlock the keyboard through the app's unlock
// dialog (the boot guard's, registered by App), for an MCP write. The
// wait ends with an error when the dialog is cancelled, after
// UNLOCK_TIMEOUT_MS, or when the keyboard goes away; the last two reject
// useKeyboard's pending unlock so no later write inherits it.

import type { McpKeyboardActions } from './tools/context'

/** The bridge gives a write five minutes in all, approval included. */
export const UNLOCK_TIMEOUT_MS = 5 * 60 * 1000
const CONNECTION_POLL_MS = 500

export interface UnlockWait {
  actions: McpKeyboardActions
  /** False once the keyboard the write is for is no longer connected. */
  stillConnected: () => boolean
  timeoutMs?: number
}

export async function waitForMcpUnlock({ actions, stillConnected, timeoutMs = UNLOCK_TIMEOUT_MS }: UnlockWait): Promise<void> {
  const unlocked = actions.waitForUnlock()
  actions.requestUnlock()
  let timer: ReturnType<typeof setTimeout> | undefined
  let poll: ReturnType<typeof setInterval> | undefined
  const stop = new Promise<never>((_, reject) => {
    const fail = (message: string) => {
      reject(new Error(message))
      actions.rejectPendingUnlock()
    }
    timer = setTimeout(() => fail('the keyboard was not unlocked in time'), timeoutMs)
    poll = setInterval(() => {
      if (!stillConnected()) fail('the keyboard was disconnected')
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
    clearTimeout(timer)
    clearInterval(poll)
  }
}
