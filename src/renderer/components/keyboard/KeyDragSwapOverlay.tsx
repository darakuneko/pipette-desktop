// SPDX-License-Identifier: GPL-2.0-or-later

import type { KleKey } from '../../../shared/kle/types'
import { KEY_SELECTED_COLOR } from './constants'
import { drawShape } from './KeyFlashOverlay'
import { encoderFaceShape, keyFaceShape, keyRotationTransform } from './key-geometry'
import type { KeySwapSlot } from './key-slot'
import type { KeyDragState } from './use-key-drag-swap'

function findSlotKey(keys: KleKey[], slot: KeySwapSlot): KleKey | undefined {
  return slot.kind === 'key'
    ? keys.find((k) => k.encoderIdx < 0 && k.row === slot.row && k.col === slot.col)
    : keys.find((k) => k.encoderIdx === slot.idx && k.encoderDir === slot.dir)
}

/** The face outline `KeyWidget` / `EncoderWidget` draw for the slot, with
 *  the key's rotation. */
function SlotOutline({ kleKey, scale, testId, solid }: { kleKey: KleKey; scale: number; testId: string; solid: boolean }) {
  const shape = kleKey.encoderIdx >= 0 ? encoderFaceShape(kleKey, scale) : keyFaceShape(kleKey, scale)
  // The target is filled lightly so it reads as "goes here"; the source
  // keeps only a dashed outline so its legend stays readable.
  return drawShape(shape, {
    'data-testid': testId,
    transform: keyRotationTransform(kleKey, scale),
    fill: solid ? KEY_SELECTED_COLOR : 'none',
    fillOpacity: solid ? 0.3 : undefined,
    stroke: KEY_SELECTED_COLOR,
    strokeWidth: 2,
    strokeDasharray: solid ? undefined : '4 3',
    pointerEvents: 'none',
  })
}

/** Marks the dragged slot and the slot under the pointer during a drag to
 *  swap (`use-key-drag-swap.ts`). Painted over the keys and never hit by
 *  the pointer, so the drop target is still found under it. */
export function KeyDragSwapOverlay({ keys, drag, scale }: { keys: KleKey[]; drag: KeyDragState; scale: number }) {
  const source = findSlotKey(keys, drag.source)
  const target = drag.target ? findSlotKey(keys, drag.target) : undefined
  return (
    <g pointerEvents="none">
      {source && <SlotOutline kleKey={source} scale={scale} testId="key-drag-source" solid={false} />}
      {target && target !== source && <SlotOutline kleKey={target} scale={scale} testId="key-drag-target" solid />}
    </g>
  )
}
