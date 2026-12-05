// SPDX-License-Identifier: GPL-2.0-or-later
// Keycodes between the QMK ids MCP clients read and write and the numbers
// the keyboard holds, under the keyboard's own Vial protocol.

import { deserialize, serialize } from '../../../shared/keycodes/keycodes'
import { withDeserializeProtocol, withSerializeProtocol } from '../../../shared/keycodes/with-protocol'

const NO_KEY_IDS = new Set(['KC_NO', 'XXXXXXX'])

/** The keycode of QMK id `id` under the keyboard's protocol. An id the
 *  keycode tables cannot read is refused (the any-keycode parser would
 *  read it as KC_NO). */
export function parseKeycode(id: unknown, protocol: number, what: string): number {
  if (typeof id !== 'string' || id.trim() === '') throw new Error(`${what} must be a QMK id such as KC_A`)
  const code = withDeserializeProtocol(protocol, () => deserialize(id.trim()))
  const valid = Number.isInteger(code) && code >= 0 && code <= 0xffff && (code !== 0 || NO_KEY_IDS.has(id.trim()))
  if (!valid) throw new Error(`${what}: ${id} is not a keycode Pipette knows`)
  return code
}

/** The QMK id of `code` under the keyboard's protocol. */
export function qmkId(code: number, protocol: number): string {
  return withSerializeProtocol(protocol, () => serialize(code))
}
