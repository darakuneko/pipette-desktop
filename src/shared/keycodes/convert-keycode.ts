// SPDX-License-Identifier: GPL-2.0-or-later
// Keycode numbers of one Vial protocol as those of another. Vial protocol 6
// numbers most keycodes above the basic ones, and the mouse keys, differently
// from the protocols before it; the names are the same.

import { keycodesV5, swapHandsFromStandIn, type VersionedKeycodeMap } from './keycodes-v5'
import { keycodesV6 } from './keycodes-v6'

const V6 = 6
/** keycodes-v5.ts gives keys that it has no v5 number for stand-ins from here. */
const V5_STAND_IN_MIN = 0x9990
const SWAP_HANDS = 0x5600
const SWAP_HANDS_KEYS = 0xf0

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

/** Whether `name` of a table is a key with a number of its own. Not so the
 *  parts of keycodes, the start of the TO range and the templates of masked
 *  keys, nor macros from 128 and TO from layer 16, which v5 gives numbers
 *  that other keys have. */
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

function namesOf(protocol: number): Map<number, string> {
  return protocol === V6 ? (namesV6 ??= buildNames(keycodesV6)) : (namesV5 ??= buildNames(keycodesV5))
}

function isLayerMod(code: number, { kc }: VersionedKeycodeMap): boolean {
  return code >= kc.QK_LAYER_MOD && code <= (kc.QK_LAYER_MOD | (0x0f << kc.QMK_LM_SHIFT) | kc.QMK_LM_MASK)
}

/** `code` of protocol `from` as the same key in protocol `to`: KC_NO when
 *  `to` lacks the key. A number without a name stays as it is, unless it is
 *  another key in `to`; so does any number of a protocol that is not known. */
export function convertKeycode(code: number, from: number, to: number): number {
  if (!keycodesDiffer(from, to)) return code
  const [source, target] = from === V6 ? [keycodesV6, keycodesV5] : [keycodesV5, keycodesV6]
  if (from !== V6 && swapHandsFromStandIn(code) !== code) return swapHandsFromStandIn(code)
  const inner = code & 0xff
  const outer = code - inner

  // SH_T(kc) and, from 0xf0, the SH_ keys have the same numbers in every
  // protocol; the key inside SH_T(kc) may not.
  if (outer === SWAP_HANDS) {
    if (inner >= SWAP_HANDS_KEYS) return code
    const key = convertKeycode(inner, from, to)
    return key < SWAP_HANDS_KEYS ? outer | key : 0
  }

  // LM(layer, mod) has its own layout: a layer shifted by the mods' width.
  if (isLayerMod(code, source)) {
    const mod = code & source.kc.QMK_LM_MASK
    if (mod > target.kc.QMK_LM_MASK) return 0
    const layer = (code - source.kc.QK_LAYER_MOD) >> source.kc.QMK_LM_SHIFT
    return target.kc.QK_LAYER_MOD | (layer << target.kc.QMK_LM_SHIFT) | mod
  }

  const template = source.maskedTemplates.get(outer)
  if (template !== undefined) return target.kc[template] | convertKeycode(inner, from, to)

  const name = namesOf(from).get(code)
  if (name === undefined) {
    const isOtherKey = namesOf(to).has(code) || target.maskedTemplates.has(outer) || isLayerMod(code, target)
    return isOtherKey ? 0 : code
  }
  const converted = target.kc[name]
  return to === V6 || converted < V5_STAND_IN_MIN ? converted : 0
}
