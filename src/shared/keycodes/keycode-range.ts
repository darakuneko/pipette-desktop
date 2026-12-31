// SPDX-License-Identifier: GPL-2.0-or-later
// Which numbers can stand for a keycode in input that a person types or
// imports. A value needs no keycode name: the keyboard takes any 16-bit one.

import { VIAL_PROTOCOL_ADVANCED_MACROS } from '../constants/protocol'

const UINT16_MAX = 0xffff

// keycodes-v5.ts gives the keys that v5 lacks (SH_TOGG, PDF(n), JS_n, ...)
// stand-in values above 16 bits, so that their names survive a round trip
// through stored data.
const V5_STAND_IN_MIN = 0x99900
const V5_STAND_IN_MAX = 0x99aff

/** Whether `v` is a keycode value: 16 bits, or a v5 stand-in. */
export function isKeycodeValue(v: unknown): v is number {
  if (typeof v !== 'number' || !Number.isInteger(v)) return false
  return (v >= 0 && v <= UINT16_MAX) || (v >= V5_STAND_IN_MIN && v <= V5_STAND_IN_MAX)
}

/** Whether a macro on a `vialProtocol` keyboard can hold `v`. The macro
 *  format holds 16 bits, so not a v5 stand-in, and reads a stored 0xFFxx as
 *  `xx << 8` (macro.ts), so 0xFF01-0xFFFF cannot be written either; below the
 *  advanced macro protocol a keycode is one byte. */
export function isMacroKeycodeValue(v: unknown, vialProtocol: number): v is number {
  if (!isKeycodeValue(v)) return false
  if (vialProtocol < VIAL_PROTOCOL_ADVANCED_MACROS) return v <= 0xff
  return v <= 0xff00
}
