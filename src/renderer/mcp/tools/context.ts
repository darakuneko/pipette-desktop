// SPDX-License-Identifier: GPL-2.0-or-later
// What an MCP tool handler reads: the connected keyboard as App's
// useKeyboard holds it, and the clock. Handlers are plain functions of
// (args, context) so they run without React; analytics and the stores
// are read through window.vialAPI.

import type { KeyboardState } from '../../hooks/keyboard-types'
import { EMPTY_UID } from '../../../shared/constants/protocol'

/** The connected keyboard. */
export interface McpKeyboard {
  state: KeyboardState
  /** The USB product name of the connected device. */
  deviceName: string
}

export interface McpToolContext {
  /** The keyboard connected right now, or null. */
  keyboard: () => McpKeyboard | null
  now: () => number
}

export type McpToolHandler = (args: unknown, context: McpToolContext) => unknown

/** What App passes to the bridge host on every render. */
export interface McpKeyboardSource {
  keyboard: KeyboardState
  /** Null while no device is connected (a loaded file or the dummy
   *  keyboard does not count). */
  deviceName: string | null
}

/** The source's keyboard when a device is connected and loaded. A
 *  loaded `.vil` / `.pipette` file or the dummy keyboard is `isDummy`
 *  and does not count, even while a device stays connected. */
export function connectedKeyboard(source: McpKeyboardSource | null): McpKeyboard | null {
  if (!source || source.deviceName === null) return null
  const { keyboard } = source
  if (keyboard.isDummy || keyboard.uid === EMPTY_UID || keyboard.loading) return null
  return { state: keyboard, deviceName: source.deviceName }
}

export const NO_KEYBOARD = 'No keyboard is connected to Pipette. Connect one in the app first.'

export function requireKeyboard(context: McpToolContext): McpKeyboard {
  const keyboard = context.keyboard()
  if (!keyboard) throw new Error(NO_KEYBOARD)
  return keyboard
}
