// SPDX-License-Identifier: GPL-2.0-or-later
// Macros of a stored keyboard file (.vil, snapshot), which holds them twice:
// as the bytes written to the keyboard (`macros`) and by name (`macroJson`).

import { VIAL_PROTOCOL_ADVANCED_MACROS } from './constants/protocol'
import { deserialize, resolve } from './keycodes/keycodes'
import { withDeserializeProtocol } from './keycodes/with-protocol'
import {
  deserializeMacro, jsonToMacroActions, macroActionsToJson, serializeAction, serializeAllMacros, splitMacroBuffer,
  type MacroAction,
} from './macro'
import type { VilFile } from './types/protocol'

/** The bytes of `macros` with a 0 byte for KC_NO and with delays that
 *  overflow, the form in which files with shifted macros hold them. */
function shiftedMacroBytes(macros: MacroAction[][], vialProtocol: number): number[] {
  const v2 = vialProtocol >= VIAL_PROTOCOL_ADVANCED_MACROS
  return macros.flatMap((actions) => [
    ...actions.flatMap((action) => {
      if (v2 || action.type === 'text') return serializeAction(action, vialProtocol)
      if (action.type === 'delay') return []
      return serializeAction({ ...action, keycodes: action.keycodes.map((kc) => kc & 0xff) }, vialProtocol)
    }),
    0,
  ])
}

/** The keycode of a macro's `name`. A name of a keycode that the connected
 *  keyboard does not have, or any such name (M1, USER01, ...) when none is
 *  connected, reads as KC_NO in `deserialize`; the protocol still knows it. */
function keycodeOf(name: string): number {
  const code = deserialize(name)
  if (code !== 0) return code
  try {
    return resolve(name)
  } catch {
    return 0
  }
}

function parseMacros(macroJson: unknown[][]): MacroAction[][] | null {
  const parsed = macroJson.map((macro) => jsonToMacroActions(JSON.stringify(macro)))
  return parsed.every((actions) => actions !== null) ? parsed : null
}

/** `macroJson` with its keycode names as numbers in hex. */
function withKeycodeNumbers(macroJson: unknown[][]): unknown[][] {
  const isKeycodeAction = (action: unknown): action is string[] =>
    Array.isArray(action) && ['tap', 'down', 'up'].includes(action[0] as string)
  return macroJson.map((macro) => macro.map((action) => isKeycodeAction(action)
    ? [action[0], ...action.slice(1).map((name) => `0x${keycodeOf(name).toString(16)}`)]
    : action))
}

/** The macros of `macros` by name, `count` of them. */
export function macroJsonOf(macros: number[], count: number, vialProtocol: number): unknown[][] {
  const split = splitMacroBuffer(macros, count)
  return Array.from({ length: count }, (_, i) =>
    JSON.parse(macroActionsToJson(deserializeMacro(split[i] ?? [], vialProtocol))) as unknown[])
}

function startsWith(bytes: number[], start: number[]): boolean {
  return start.length <= bytes.length && start.every((byte, i) => byte === bytes[i])
}

/** `vil` with macros that are what its keyboard holds: `macros` with the
 *  right numbers, and a `macroJson` that says the same.
 *
 *  - Files exist whose `macros` hold a 0 byte inside a macro, for a KC_NO or
 *    for a delay above the format's maximum. That byte ends the macro, so
 *    every macro after it has the wrong number. Bytes that are exactly that
 *    form of `macroJson` are rebuilt from it.
 *  - `macroJson` can lack keys that the bytes have: a name that was unknown
 *    when the file was saved is a KC_NO in it, and one that is unknown now
 *    reads as KC_NO. It is made anew from the bytes then. The bytes may go on after the last macro, as a buffer read from
 *    a keyboard does.
 *
 *  `fallbackProtocol` is for a file without its Vial protocol. */
export function withStoredMacros<T extends Pick<VilFile, 'macros' | 'macroJson' | 'vialProtocol'>>(
  vil: T,
  fallbackProtocol: number,
): T {
  const { macros, macroJson } = vil
  if (macros.length === 0 || !macroJson) return vil
  const protocol = vil.vialProtocol ?? fallbackProtocol

  const [read, named] = withDeserializeProtocol(protocol, () =>
    [parseMacros(macroJson), parseMacros(withKeycodeNumbers(macroJson))])
  if (read && startsWith(macros, serializeAllMacros(read, protocol))) return vil

  const shifted = named && shiftedMacroBytes(named, protocol)
  const inPlace = shifted?.length === macros.length && startsWith(macros, shifted)
    ? serializeAllMacros(named!, protocol)
    : macros
  return { ...vil, macros: inPlace, macroJson: macroJsonOf(inPlace, macroJson.length, protocol) }
}
