// SPDX-License-Identifier: GPL-2.0-or-later
// How the keycodes and macros of a vial-gui `.vil` file differ from
// Pipette's: the names vial-gui does not know, keycodes written in hex, and
// macro text that Pipette's macros do not hold.

import { convertKeycode, isKnownVialProtocol, keycodesDiffer } from './keycodes/convert-keycode'
import { deserialize, getProtocol, serialize } from './keycodes/keycodes'
import { macroTextWithoutInvalid } from './macro'

/** Masks that vial-gui's keycodes and expressions do not have. */
const UNKNOWN_MASK = /^(LCSG|LSAG|RCA|RMEH|RSG|RCSG|RAG|RCAG|RSAG|RHYPR|(LCSG|LSAG|RCA|RMEH|RSG|RCSG|RAG|RSAG|RALL)_T|LM\d+|SH_T)\(/
/** Keys that vial-gui does not have, also inside a mask it has. */
const UNKNOWN_KEY = /(^|\()KC_LANG[345]\)?$/
const UNKNOWN_NAME = /^(SH_(TOGG|TT|MON|MOFF|OFF|ON|OS)|SQ_\w+|JS_\d+|LM_(ON|OFF|TOGG|NEXT|PREV|BRIU|BRID|SPDU|SPDD)|QK_(VELOCIKEY_TOGGLE|LEADER|LOCK|ONE_SHOT_(ON|OFF|TOGGLE)|KEY_OVERRIDE_(TOGGLE|ON|OFF)|DYNAMIC_TAPPING_TERM_(PRINT|UP|DOWN)|AUTOCORRECT_(ON|OFF|TOGGLE)))$/

const HEX = /^0x[0-9a-f]+$/i

const toHex = (code: number): string => `0x${code.toString(16)}`

/** Whether vial-gui knows `name`; it reads one that it does not know as
 *  KC_NO, and hex as the keycode it is. */
function isVialGuiName(name: string): boolean {
  return !UNKNOWN_MASK.test(name) && !UNKNOWN_KEY.test(name) && !UNKNOWN_NAME.test(name)
}

/** `name`, or the hex of its `code` where vial-gui does not know the name.
 *  Not so without a number that means this key to vial-gui: a key that the
 *  protocol lacks has a stand-in above 16 bits (keycodes-v5.ts), on which
 *  vial-gui stops loading the file, and an unknown protocol does not say
 *  which key a number is. */
function nameOrHex(name: string, code: number): string {
  return isVialGuiName(name) || code > 0xffff || !isKnownVialProtocol(getProtocol()) ? name : toHex(code)
}

/** `code` as text that vial-gui reads as the same key, if it can. */
export function vialGuiKeycode(code: number): string {
  return nameOrHex(serialize(code), code)
}

/** `macro` (`macroActionsToJson`, macro.ts) with each keycode, an argument of
 *  a tap, down or up action, put through `change`. */
function mapMacroKeycodes(macro: unknown[], change: (keycode: unknown) => unknown): unknown[] {
  return macro.map((action) => Array.isArray(action) && ['tap', 'down', 'up'].includes(action[0] as string)
    ? [action[0], ...action.slice(1).map(change)]
    : action)
}

/** `macro` with its keycodes as `vialGuiKeycode` writes them. */
export function vialGuiMacro(macro: unknown[]): unknown[] {
  return mapMacroKeycodes(macro, (name) =>
    typeof name === 'string' ? nameOrHex(name, deserialize(name)) : name)
}

/** The parsed vial-gui file `data` with its hex keycodes as those of the same
 *  keys in `vialProtocol`. A name stands for the same key in every protocol;
 *  a number only in that of the file. */
export function withHexKeycodesOf(data: Record<string, unknown>, vialProtocol: number): Record<string, unknown> {
  const from = data.vial_protocol as number | undefined
  if (!keycodesDiffer(from, vialProtocol)) return data

  const change = (value: unknown): unknown => {
    if (Array.isArray(value)) return value.map(change)
    return typeof value === 'string' && HEX.test(value) ? toHex(convertKeycode(Number(value), from, vialProtocol)) : value
  }
  const changeFields = (entries: unknown, fields: string[]): unknown => Array.isArray(entries)
    ? entries.map((entry: Record<string, unknown>) =>
        Object.fromEntries(Object.entries(entry).map(([field, value]) => [field, fields.includes(field) ? change(value) : value])))
    : entries
  return {
    ...data,
    layout: change(data.layout),
    encoder_layout: change(data.encoder_layout),
    tap_dance: change(data.tap_dance),
    combo: change(data.combo),
    key_override: changeFields(data.key_override, ['trigger', 'replacement']),
    alt_repeat_key: changeFields(data.alt_repeat_key, ['keycode', 'alt_keycode']),
    macro: Array.isArray(data.macro)
      ? data.macro.map((macro: unknown) => Array.isArray(macro) ? mapMacroKeycodes(macro, change) : macro)
      : data.macro,
  }
}

/** `macros` without the text characters a macro cannot type, and the numbers
 *  of the macros that had any. */
export function withoutInvalidMacroText(macros: unknown[][]): { macros: unknown[][]; changed: number[] } {
  const changed: number[] = []
  const cleaned = macros.map((macro, index) => {
    if (!Array.isArray(macro)) return macro
    let found = false
    const actions = macro.flatMap((action): unknown[] => {
      if (!Array.isArray(action) || action[0] !== 'text' || typeof action[1] !== 'string') return [action]
      const text = macroTextWithoutInvalid(action[1])
      if (text === action[1]) return [action]
      found = true
      return text === '' ? [] : [['text', text]]
    })
    if (!found) return macro
    changed.push(index)
    return actions
  })
  return { macros: cleaned, changed }
}
