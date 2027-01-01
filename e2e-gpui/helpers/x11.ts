// SPDX-License-Identifier: GPL-2.0-or-later
//
// The app's windows on a test's X server: how many are on screen, and the
// close request a window manager's button would send (there is no window
// manager). The window is found by _NET_WM_PID.

import { clientMessage, connectX, type XClient } from '../../e2e-tauri/helpers/x11/x-client'
import type { Desktop } from './desktop'

interface Found {
  x: XClient
  windows: number[]
  protocols: number
  deleteWindow: number
}

async function withWindows<T>(desktop: Desktop, pid: number, act: (found: Found) => Promise<T>): Promise<T> {
  // Xvfb runs without authorization.
  const x = await connectX(desktop.env.DISPLAY, null, { timeoutMs: 5_000 })
  try {
    const [netWmPid, protocols, deleteWindow] = await Promise.all(
      ['_NET_WM_PID', 'WM_PROTOCOLS', 'WM_DELETE_WINDOW'].map((name) => x.internAtom(name)),
    )
    const windows: number[] = []
    for (const window of await x.queryTree(x.root)) {
      try {
        const owner = await x.getProperty(window, netWmPid)
        if (owner?.format === 32 && owner.value.readUInt32LE(0) === pid && (await x.isViewable(window))) {
          windows.push(window)
        }
      } catch (err) {
        // Destroyed since the listing.
        if (!(err instanceof Error) || !err.message.startsWith('X error')) throw err
      }
    }
    return await act({ x, windows, protocols, deleteWindow })
  } finally {
    x.close()
  }
}

/** The X id of the process's one window. */
export function windowOf(desktop: Desktop, pid: number): Promise<number> {
  return withWindows(desktop, pid, async ({ windows }) => {
    if (windows.length !== 1) throw new Error(`expected one window of process ${pid}, found ${windows.length}`)
    return windows[0]
  })
}

/** How many windows of the process are on screen. */
export function windowCount(desktop: Desktop, pid: number): Promise<number> {
  return withWindows(desktop, pid, async ({ windows }) => windows.length)
}

/** Makes the process's window the active one. */
export function focusWindow(desktop: Desktop, pid: number): Promise<void> {
  return withWindows(desktop, pid, async ({ x, windows }) => {
    if (windows.length !== 1) throw new Error(`expected one window of process ${pid}, found ${windows.length}`)
    x.focus(windows[0])
    await x.sync()
  })
}

/** Asks the process's one window to close. */
export function closeWindow(desktop: Desktop, pid: number): Promise<void> {
  return withWindows(desktop, pid, async ({ x, windows, protocols, deleteWindow }) => {
    if (windows.length !== 1) throw new Error(`expected one window of process ${pid}, found ${windows.length}`)
    x.sendEvent(windows[0], clientMessage(windows[0], protocols, [deleteWindow, 0]))
    await x.sync()
  })
}
