// SPDX-License-Identifier: GPL-2.0-or-later
// The part of a stored keyboard file that the connected keyboard has room
// for: what applyVilFile (useKeyboardPersistence.ts) writes, and what the
// approval request of restore_snapshot (mcp/tools/restore.ts) shows.

import { splitMacroBuffer } from '../../shared/macro'
import type { VilFile } from '../../shared/types/protocol'
import { qmkSettingWidth } from '../../shared/qmk-settings-normalize'
import type { KeyboardState } from './keyboard-types'
import { padMacroBuffer } from './pad-macro-buffer'

type KeyboardShape = Pick<
  KeyboardState,
  | 'keymap'
  | 'encoderLayout'
  | 'macroCount'
  | 'macroBufferSize'
  | 'tapDanceEntries'
  | 'comboEntries'
  | 'keyOverrideEntries'
  | 'altRepeatKeyEntries'
  | 'supportedQsids'
>

/** The keycodes at the positions the keyboard has. -1 marks an encoder the
 *  file's keyboard did not have (`hasValidKeycodes` in vil-file.ts). */
function atPositionsOf(record: Record<string, number>, positions: Map<string, number>): Record<string, number> {
  return Object.fromEntries(Object.entries(record).filter(([position, code]) => code !== -1 && positions.has(position)))
}

/** `data` with all the bytes the setting has. Snapshots exist that hold only
 *  as many as the number needs, too few for a reader such as
 *  `resolveTappingTerm` (qmk-settings-tapping-term.ts). */
function withAllBytes(qsid: number, data: number[]): number[] {
  const missing = Math.max(0, qmkSettingWidth(qsid) - data.length)
  return [...data, ...new Array<number>(missing).fill(0)]
}

/** The macros of `vil` as the keyboard's whole buffer, or null when they do
 *  not fit. The firmware plays no macro at all while the last byte of the
 *  buffer is not 0, and an unwritten tail keeps old macros that a key can
 *  still play. Empty `macros` stand for a file that leaves the keyboard's
 *  macros alone. */
function limitMacros(vil: VilFile, keyboard: KeyboardShape): Pick<VilFile, 'macros' | 'macroJson'> | null {
  const { macroCount, macroBufferSize } = keyboard
  // An empty list names no macros, whatever the bytes hold.
  const macroJson = vil.macroJson?.length ? vil.macroJson : undefined
  if (vil.macros.length === 0 || macroCount === 0 || macroBufferSize === 0) return { macros: [], macroJson: undefined }

  // The bytes may go on after the last macro of the file's keyboard, as a
  // buffer read from a keyboard does; `macroJson` tells how many it had.
  const count = Math.min(macroCount, macroJson?.length ?? macroCount)
  const used = splitMacroBuffer(vil.macros, count).flatMap((macro) => [...macro, 0])
  // The macros after the last one with content need no bytes of their own.
  const contentLength = used.findLastIndex((byte) => byte !== 0) + 1
  if (contentLength >= macroBufferSize) return null

  return {
    macros: padMacroBuffer(used.slice(0, contentLength), macroBufferSize),
    macroJson: macroJson && Array.from({ length: macroCount }, (_, i) => macroJson[i] ?? []),
  }
}

/** `vil`, already in the keyboard's Vial protocol (`vilForKeyboard` in
 *  vil-protocol.ts), without the keys, encoders, entries, macros and QMK
 *  settings the keyboard does not have; null when its macros do not fit in
 *  the keyboard's macro buffer. */
export function limitVilToKeyboard(vil: VilFile, keyboard: KeyboardShape): VilFile | null {
  const macros = limitMacros(vil, keyboard)
  if (!macros) return null
  return {
    ...vil,
    ...macros,
    keymap: atPositionsOf(vil.keymap, keyboard.keymap),
    encoderLayout: atPositionsOf(vil.encoderLayout, keyboard.encoderLayout),
    tapDance: vil.tapDance.slice(0, keyboard.tapDanceEntries.length),
    combo: vil.combo.slice(0, keyboard.comboEntries.length),
    keyOverride: vil.keyOverride.slice(0, keyboard.keyOverrideEntries.length),
    altRepeatKey: vil.altRepeatKey.slice(0, keyboard.altRepeatKeyEntries.length),
    // qmkSettingsSet rejects on a non-zero status byte, so one unsupported
    // qsid would abort the rest of the restore.
    qmkSettings: Object.fromEntries(
      Object.entries(vil.qmkSettings)
        .filter(([qsid]) => keyboard.supportedQsids.has(Number(qsid)))
        .map(([qsid, data]) => [qsid, withAllBytes(Number(qsid), data)]),
    ),
  }
}
