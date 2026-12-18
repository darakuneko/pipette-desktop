// SPDX-License-Identifier: GPL-2.0-or-later

/** One keycode slot on the keyboard: a key, or one direction (0 = CW,
 *  1 = CCW) of an encoder. */
export type KeySwapSlot =
  | { kind: 'key'; row: number; col: number }
  | { kind: 'encoder'; idx: number; dir: 0 | 1 }

/** A `data-key-pos` / `data-encoder-pos` attribute value (`"<a>,<b>"`) read
 *  back into its two numbers, or null when either side isn't one. */
export function parsePosAttr(raw: string | null): [number, number] | null {
  const [a, b] = (raw ?? '').split(',').map(Number)
  return Number.isFinite(a) && Number.isFinite(b) ? [a, b] : null
}

/** The slot whose `KeyWidget` / `EncoderWidget` group contains `el`, read
 *  from the `data-key-pos` / `data-encoder-pos` attribute the group
 *  carries. Null for anything outside such a group. */
export function slotFromElement(el: Element | null): KeySwapSlot | null {
  const group = el?.closest('[data-key-pos],[data-encoder-pos]')
  if (!group) return null
  const keyPos = group.getAttribute('data-key-pos')
  if (keyPos !== null) {
    const pos = parsePosAttr(keyPos)
    return pos ? { kind: 'key', row: pos[0], col: pos[1] } : null
  }
  const pos = parsePosAttr(group.getAttribute('data-encoder-pos'))
  if (!pos || (pos[1] !== 0 && pos[1] !== 1)) return null
  return { kind: 'encoder', idx: pos[0], dir: pos[1] }
}

export function sameSlot(a: KeySwapSlot | null, b: KeySwapSlot | null): boolean {
  if (a === null || b === null) return a === b
  if (a.kind === 'key') return b.kind === 'key' && a.row === b.row && a.col === b.col
  return b.kind === 'encoder' && a.idx === b.idx && a.dir === b.dir
}
