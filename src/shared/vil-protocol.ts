// SPDX-License-Identifier: GPL-2.0-or-later
// A stored keyboard file (.vil, snapshot) for a keyboard of another Vial
// protocol. The file holds keycodes as numbers, which are not the same in
// every protocol.

import { FAV_KEYCODE_FIELDS } from './favorite-data'
import { convertKeycode, isKnownVialProtocol, keycodesDiffer } from './keycodes/convert-keycode'
import { isMacroKeycodeValue } from './keycodes/keycode-range'
import { withSerializeProtocol } from './keycodes/with-protocol'
import { deserializeAllMacros, serializeMacrosOver, type MacroAction } from './macro'
import type { VilFile } from './types/protocol'
import { macroJsonOf, withStoredMacros } from './vil-macros'

/** Runs `body`, which must be synchronous, with the keycode names of the
 *  protocol of `vil`, for an export that names its keycodes. Unlike
 *  `vilForKeyboard`, this loses no key that another protocol lacks. */
export function withKeycodesOf<T>(vil: Pick<VilFile, 'vialProtocol'>, body: () => T): T {
  return withSerializeProtocol(isKnownVialProtocol(vil.vialProtocol) ? vil.vialProtocol : undefined, body)
}

/** `vil` as a keyboard of `vialProtocol` holds it: its macros put right
 *  (`withStoredMacros`), and its keycodes those of the same keys. A file
 *  that does not say its protocol is taken to be of the keyboard's. */
export function vilForKeyboard(vil: VilFile, vialProtocol: number): VilFile {
  const stored = withStoredMacros(vil, vialProtocol)
  const from = stored.vialProtocol
  if (!keycodesDiffer(from, vialProtocol)) return stored

  const convert = (code: number): number => convertKeycode(code, from, vialProtocol)
  const convertRecord = (record: Record<string, number>): Record<string, number> =>
    Object.fromEntries(Object.entries(record).map(([key, code]) => [key, convert(code)]))
  const convertEntries = <T extends object>(type: 'tapDance' | 'combo' | 'keyOverride' | 'altRepeatKey', entries: T[]): T[] =>
    entries.map((entry) => Object.fromEntries(
      Object.entries(entry).map(([field, value]) => [field, FAV_KEYCODE_FIELDS[type].includes(field) ? convert(value) : value]),
    ) as T)
  const convertAction = (action: MacroAction): MacroAction => 'keycodes' in action
    ? { ...action, keycodes: action.keycodes.map(convert).filter((code) => isMacroKeycodeValue(code, vialProtocol)) }
    : action

  const converted: VilFile = {
    ...stored,
    vialProtocol,
    keymap: convertRecord(stored.keymap),
    encoderLayout: convertRecord(stored.encoderLayout),
    tapDance: convertEntries('tapDance', stored.tapDance),
    combo: convertEntries('combo', stored.combo),
    keyOverride: convertEntries('keyOverride', stored.keyOverride),
    altRepeatKey: convertEntries('altRepeatKey', stored.altRepeatKey),
  }
  if (stored.macros.length > 0) {
    const macros = deserializeAllMacros(stored.macros, from, stored.macroJson?.length ?? Infinity)
    converted.macros = serializeMacrosOver(stored.macros, macros.map((actions) => actions.map(convertAction)), vialProtocol)
    // Keep the length: the zeros end the macros that only the keyboard has.
    while (converted.macros.length < stored.macros.length) converted.macros.push(0)
    if (stored.macroJson) converted.macroJson = macroJsonOf(converted.macros, stored.macroJson.length, vialProtocol)
  }
  return converted
}
