// SPDX-License-Identifier: GPL-2.0-or-later
// The MCP set_macro tool: replaces one macro of the keyboard whose keymap
// Pipette is showing, given in the form get_macros returns. Every macro is
// written again as one buffer (as the macro editor saves), which has to fit
// the keyboard's macro memory. Vial accepts a macro buffer write only while the keyboard is
// unlocked, so the write always asks for the unlock (the macro editor's
// Save does the same through its guardAll).

import { VIAL_PROTOCOL_ADVANCED_MACROS } from '../../../shared/constants/protocol'
import {
  isValidMacroText,
  macroActionsToJson,
  serializeAllMacros,
  type MacroAction,
} from '../../../shared/macro'
import { isMacroKeycodeValue } from '../../../shared/keycodes/keycode-range'
import { withSerializeProtocol } from '../../../shared/keycodes/with-protocol'
import { keyboardMacros } from '../../hooks/keyboard-macros'
import type { KeyboardState } from '../../hooks/keyboard-types'
import { runApprovedWrite } from '../run-approved-write'
import { asArgs, requiredInt } from './args'
import { requireWriter, type McpToolContext } from './context'
import { parseKeycode } from './keycode-ids'

export const MAX_MACRO_ACTIONS = 256
/** The longest delay the macro editors offer (vial-gui's 64 s). */
export const MAX_MACRO_DELAY_MS = 64000

/** The keyboard's macros, one list of actions per macro slot. */
function currentMacros(state: KeyboardState): MacroAction[][] {
  const parsed = keyboardMacros(state) ?? []
  return Array.from({ length: state.macroCount }, (_, i) => parsed[i] ?? [])
}

function parseAction(raw: unknown, protocol: number, at: string): MacroAction {
  if (!Array.isArray(raw) || raw.length === 0 || typeof raw[0] !== 'string') {
    throw new Error(`${at} must be ["text", "..."], ["tap"|"down"|"up", "KC_...", ...] or ["delay", ms]`)
  }
  const [type, ...rest] = raw as [string, ...unknown[]]
  const advanced = protocol >= VIAL_PROTOCOL_ADVANCED_MACROS
  switch (type) {
    case 'text': {
      const text = rest[0]
      if (rest.length !== 1 || typeof text !== 'string' || text === '' || !isValidMacroText(text)) {
        throw new Error(`${at}: text must be one non-empty string of printable ASCII`)
      }
      return { type, text }
    }
    case 'tap':
    case 'down':
    case 'up': {
      if (rest.length === 0) throw new Error(`${at}: ${type} needs at least one keycode`)
      const keycodes = rest.map((id, i) => parseKeycode(id, protocol, `${at}[${i + 1}]`))
      // A keycode is stored as its own byte below 256, and a 0 byte ends the
      // macro (shared/macro.ts, as vial-gui encodes it); 2-byte keycodes are
      // encoded without a 0 byte.
      if (keycodes.includes(0)) throw new Error(`${at}: KC_NO cannot be part of a macro`)
      if (!keycodes.every((code) => isMacroKeycodeValue(code, protocol))) {
        const reason = advanced ? 'a macro cannot hold this keycode' : "this keyboard's macros take only basic keycodes"
        throw new Error(`${at}: ${reason}`)
      }
      return { type, keycodes }
    }
    case 'delay': {
      if (!advanced) throw new Error(`${at}: this keyboard's macros have no delays`)
      const ms = rest[0]
      if (rest.length !== 1 || typeof ms !== 'number' || !Number.isInteger(ms) || ms < 0 || ms > MAX_MACRO_DELAY_MS) {
        throw new Error(`${at}: delay must be an integer from 0 to ${MAX_MACRO_DELAY_MS} ms`)
      }
      return { type, delay: ms }
    }
    default:
      throw new Error(`${at}: ${type} is not a macro action`)
  }
}

function macroText(actions: MacroAction[], protocol: number): string {
  return withSerializeProtocol(protocol, () => macroActionsToJson(actions))
}

export async function setMacro(args: unknown, context: McpToolContext): Promise<unknown> {
  const { keyboard, writer, actions } = requireWriter(context)
  const { state } = keyboard
  if (state.macroCount === 0) throw new Error('this keyboard has no macros')
  const parsed = asArgs(args)
  const index = requiredInt(parsed, 'index', state.macroCount)
  const raw = parsed.actions
  if (!Array.isArray(raw) || raw.length > MAX_MACRO_ACTIONS) {
    throw new Error(`actions must be a list of at most ${MAX_MACRO_ACTIONS} actions`)
  }
  const protocol = state.vialProtocol
  const next = raw.map((action: unknown, i) => parseAction(action, protocol, `actions[${i}]`))
  const macros = currentMacros(state)
  const updated = macros.map((m, i) => (i === index ? next : m))
  const buffer = serializeAllMacros(updated, protocol)
  if (buffer.length > state.macroBufferSize) {
    throw new Error(`the macros would take ${buffer.length} bytes; this keyboard has ${state.macroBufferSize}`)
  }
  const before = macroText(macros[index], protocol)
  const after = macroText(next, protocol)
  const read = (s: KeyboardState | undefined) => JSON.stringify(s?.macroBuffer ?? null)
  return runApprovedWrite({
    context, writer, actions,
    uid: state.uid,
    request: { tool: 'set_macro', sections: [{ title: 'macros', changes: [{ label: String(index), before, after }] }], backup: true },
    hasChanges: before !== after,
    before: read(state),
    readBefore: () => read(context.keyboard()?.state),
    needsUnlock: () => context.keyboard()?.state.unlockStatus.unlocked === false,
    write: () => actions.setMacroBuffer(buffer, updated),
    summary: { index, actions: JSON.parse(after) as unknown },
  })
}
