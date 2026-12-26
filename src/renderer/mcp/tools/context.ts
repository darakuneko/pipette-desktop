// SPDX-License-Identifier: GPL-2.0-or-later
// What an MCP tool handler reads: the keyboard whose keymap Pipette is
// showing, as App's useKeyboard holds it, and the clock. Handlers are plain
// functions of (args, context) so they run without React; analytics and the
// stores are read through window.vialAPI.

import type { RefObject } from 'react'
import type { ApplyVilResult, BulkKeyEntry, KeyboardState } from '../../hooks/keyboard-types'
import type { MacroAction } from '../../../shared/macro'
import type {
  AltRepeatKeyEntry,
  ComboEntry,
  KeyOverrideEntry,
  TapDanceEntry,
  VilFile,
} from '../../../shared/types/protocol'
import { EMPTY_UID } from '../../../shared/constants/protocol'
import type { McpApprovalOutcome, McpApprovalRequest } from '../approval-store'

/** The keyboard whose keymap Pipette is showing. */
export interface McpKeyboard {
  state: KeyboardState
  /** The USB product name of the device whose keymap is shown. */
  deviceName: string
}

/** The useKeyboard writers the write tools use; each writes the device
 *  and App's state together. */
export interface McpKeyboardActions {
  setKeysBulk: (entries: BulkKeyEntry[], options?: { shouldContinue?: () => boolean }) => Promise<void>
  setLayerName: (layer: number, name: string) => void
  applyVilFile: (vil: VilFile) => Promise<ApplyVilResult>
  serialize: () => VilFile
  /** The `.vil` text the editor's Save writes. */
  serializeVialGui: () => string
  setComboEntry: (index: number, entry: ComboEntry) => Promise<void>
  setTapDanceEntry: (index: number, entry: TapDanceEntry) => Promise<void>
  setKeyOverrideEntry: (index: number, entry: KeyOverrideEntry) => Promise<void>
  setAltRepeatKeyEntry: (index: number, entry: AltRepeatKeyEntry) => Promise<void>
  setMacroBuffer: (buffer: number[], parsedMacros?: MacroAction[][]) => Promise<void>
  /** The macro writes still running (a save in the window), or null. */
  pendingMacroWrites: () => Promise<void> | null
  /** Records a QMK setting the caller wrote to the device. */
  updateQmkSettingsValue: (qsid: number, data: number[]) => void
  setEncoder: (layer: number, idx: number, direction: number, keycode: number) => Promise<void>
  setLayoutOptions: (options: number) => Promise<void>
  setBacklightBrightness: (value: number) => Promise<void>
  setBacklightEffect: (value: number) => Promise<void>
  setRgblightBrightness: (value: number) => Promise<void>
  setRgblightEffect: (index: number) => Promise<void>
  setRgblightEffectSpeed: (value: number) => Promise<void>
  setRgblightColor: (hue: number, saturation: number) => Promise<void>
  /** Writes every VialRGB value at once. */
  setVialRGB: (mode: number, speed: number, hue: number, saturation: number, value: number) => Promise<void>
  /** Shows the unlock dialog. */
  requestUnlock: () => void
  /** Resolves once the keyboard is unlocked; rejects when the dialog is
   *  cancelled or rejectPendingUnlock is called. */
  waitForUnlock: () => Promise<void>
  rejectPendingUnlock: () => void
}

/** What the write tools need besides the keyboard's state. */
export interface McpWriter {
  /** The writers, or null while App has not passed them. */
  actions: () => McpKeyboardActions | null
  /** Asks the user in the approval modal, or approves at once while
   *  auto-approve is on; an aborted `signal` cancels. */
  approve: (request: McpApprovalRequest, signal: AbortSignal) => Promise<McpApprovalOutcome>
  /** Closes the modal an approved request kept open while it was written. */
  endApproval: () => void
  /** Drops the keymap editor's undo history (why and when:
   *  `ApprovedWrite.clearsKeymapHistory` in run-approved-write.ts). */
  clearKeymapHistory: () => void
}

export interface McpToolContext {
  /** The keyboard whose keymap Pipette is showing right now, or null. */
  keyboard: () => McpKeyboard | null
  now: () => number
  /** Absent where only the read tools run. */
  writer?: McpWriter
  /** Aborted when the bridge answered the request without the page. */
  signal?: AbortSignal
  /** Resolves once the page has rendered after the call (so `keyboard`
   *  shows what a write just changed), or after a short bound when nothing
   *  renders. Absent outside the bridge host. */
  rendered?: () => Promise<void>
}

export type McpToolHandler = (args: unknown, context: McpToolContext) => unknown

/** What App passes to the bridge host on every render. */
export interface McpKeyboardSource {
  keyboard: KeyboardState
  /** Null until a device is selected from the device list and its keymap
   *  shown (a loaded file or the dummy keyboard does not count). */
  deviceName: string | null
  actions?: McpKeyboardActions
  /** The keymap editor, whose undo history a keymap write clears. */
  keymapEditorRef?: RefObject<{ clearHistory: () => void } | null>
}

/** The source's keyboard when its keymap is shown: a device is selected
 *  and loaded. A device only listed on the device selection screen has no
 *  deviceName. A loaded `.vil` / `.pipette` file or the dummy keyboard
 *  is `isDummy` and does not count, even while a device stays selected. */
export function shownKeyboard(source: McpKeyboardSource | null): McpKeyboard | null {
  if (!source || source.deviceName === null) return null
  const { keyboard } = source
  if (keyboard.isDummy || keyboard.uid === EMPTY_UID || keyboard.loading) return null
  return { state: keyboard, deviceName: source.deviceName }
}

export const NO_KEYBOARD =
  "No keyboard's keymap is shown in Pipette. Select a keyboard from the device list in Pipette to show its keymap."

export function requireKeyboard(context: McpToolContext): McpKeyboard {
  const keyboard = context.keyboard()
  if (!keyboard) throw new Error(NO_KEYBOARD)
  return keyboard
}

export function requireWriter(context: McpToolContext): { keyboard: McpKeyboard; writer: McpWriter; actions: McpKeyboardActions } {
  const keyboard = requireKeyboard(context)
  const writer = context.writer
  const actions = writer?.actions()
  if (!writer || !actions) throw new Error('Pipette cannot write to the keyboard right now.')
  return { keyboard, writer, actions }
}
