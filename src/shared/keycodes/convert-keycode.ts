// SPDX-License-Identifier: GPL-2.0-or-later
// Keycode numbers of one Vial protocol as those of another. Vial protocol 6
// numbers most keycodes above the basic ones, and the mouse keys, differently
// from the protocols before it; the names are the same.

import { keycodesV5, type VersionedKeycodeMap } from './keycodes-v5'
import { keycodesV6 } from './keycodes-v6'

const V6 = 6
/** v5 has no keycode for these keys: keycodes-v5.ts gives them stand-ins. */
const V5_STAND_IN_MIN = 0x9990

/** Whether `protocol` is a Vial protocol a keyboard reports. A stored file
 *  can also hold -1 (made from a definition alone) or 9 (made from a file
 *  without a protocol), which do not say how its keycodes are numbered. */
export function isKnownVialProtocol(protocol: number | undefined): protocol is number {
  return protocol !== undefined && Number.isInteger(protocol) && protocol >= 0 && protocol <= V6
}

/** Whether both protocols are known and number their keycodes differently. */
export function keycodesDiffer(from: number | undefined, to: number): from is number {
  return isKnownVialProtocol(from) && isKnownVialProtocol(to) && (from === V6) !== (to === V6)
}

/** Names of the table that are no keycode of their own (parts of keycodes,
 *  the start of the TO range, templates of masked ones), or that firmware does not have (macros from
 *  128, layers from 16 in TO), whose numbers others share. */
function isKeycodeName(name: string): boolean {
  if (/^(MOD_|QMK_|QK_TO$)/.test(name) || name.endsWith('(kc)')) return false
  const numbered = /^(M|TO\()(\d+)\)?$/.exec(name)
  return !numbered || Number(numbered[2]) < (numbered[1] === 'M' ? 128 : 16)
}

function buildNames({ kc }: VersionedKeycodeMap): Map<number, string> {
  const names = new Map<number, string>()
  for (const [name, code] of Object.entries(kc)) {
    // v5 gives USER00-USER17 the numbers of M110-M127.
    if (isKeycodeName(name) && (!names.has(code) || name.startsWith('USER'))) names.set(code, name)
  }
  return names
}

let namesV5: Map<number, string> | null = null
let namesV6: Map<number, string> | null = null

/** `code` of protocol `from` as the same key in protocol `to`. A number
 *  without a name, or of a protocol that is not known, stays as it is; a key
 *  that `to` lacks is KC_NO. */
export function convertKeycode(code: number, from: number, to: number): number {
  if (!keycodesDiffer(from, to)) return code
  const [source, target] = from === V6 ? [keycodesV6, keycodesV5] : [keycodesV5, keycodesV6]
  const names = from === V6 ? (namesV6 ??= buildNames(keycodesV6)) : (namesV5 ??= buildNames(keycodesV5))

  // LM(layer, mod) has its own layout: a layer shifted by the mods' width.
  const { QK_LAYER_MOD: base, QMK_LM_SHIFT: shift, QMK_LM_MASK: mask } = source.kc
  if (code >= base && code <= (base | (0x0f << shift) | mask)) {
    const mod = code & mask
    if (mod > target.kc.QMK_LM_MASK) return 0
    return target.kc.QK_LAYER_MOD | (((code - base) >> shift) << target.kc.QMK_LM_SHIFT) | mod
  }

  const inner = code & 0xff
  const template = source.maskedTemplates.get(code - inner)
  if (template !== undefined) {
    const outer = target.kc[template]
    return isStandIn(outer, target) ? 0 : outer | convertKeycode(inner, from, to)
  }

  const name = names.get(code)
  if (name === undefined) return code
  const converted = target.kc[name]
  return isStandIn(converted, target) ? 0 : converted
}

function isStandIn(code: number, { kc }: VersionedKeycodeMap): boolean {
  return kc === keycodesV5.kc && code >= V5_STAND_IN_MIN
}
