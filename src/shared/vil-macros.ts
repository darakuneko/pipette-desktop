// SPDX-License-Identifier: GPL-2.0-or-later
// Macros of a stored keyboard file (.vil, snapshot), which holds them twice:
// as the bytes written to the keyboard (`macros`) and by name (`macroJson`).

import { VIAL_PROTOCOL_ADVANCED_MACROS } from './constants/protocol'
import { withDeserializeProtocol } from './keycodes/with-protocol'
import { jsonToMacroActions, serializeAction, serializeAllMacros, type MacroAction } from './macro'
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

/** `vil` with macros that have their right numbers.
 *
 *  Files exist whose `macros` hold a 0 byte inside a macro, for a KC_NO or
 *  for a delay above the format's maximum. That byte ends the macro, so every
 *  macro after it has the wrong number, while `macroJson` has the macros as
 *  the user made them. Only bytes that are exactly that form of `macroJson`
 *  are rebuilt: a KC_NO in `macroJson` alone can also stand for a name that
 *  was unknown when the file was saved, whose bytes are right. A rebuilt file
 *  loses its `macroJson`, so that the macros shown are those of the bytes.
 *
 *  `fallbackProtocol` is for a file without its Vial protocol. */
export function withMacrosInPlace<T extends Pick<VilFile, 'macros' | 'macroJson' | 'vialProtocol'>>(
  vil: T,
  fallbackProtocol: number,
): T {
  const { macros, macroJson } = vil
  if (macros.length === 0 || !macroJson) return vil
  const protocol = vil.vialProtocol ?? fallbackProtocol
  const parsed = withDeserializeProtocol(protocol, () => macroJson.map((m) => jsonToMacroActions(JSON.stringify(m))))
  if (!parsed.every((actions) => actions !== null)) return vil
  const same = (a: number[], b: number[]) => a.length === b.length && a.every((byte, i) => byte === b[i])
  if (!same(macros, shiftedMacroBytes(parsed, protocol))) return vil
  const inPlace = serializeAllMacros(parsed, protocol)
  return same(macros, inPlace) ? vil : { ...vil, macros: inPlace, macroJson: undefined }
}
