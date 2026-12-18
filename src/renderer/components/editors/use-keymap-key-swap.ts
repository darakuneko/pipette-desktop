// SPDX-License-Identifier: GPL-2.0-or-later
//
// The write side of drag to swap (`use-key-drag-swap.ts` handles the
// pointer): swaps the whole keycodes of two slots — keys and encoder
// directions alike — on the current layer, as one undo step.

import { useCallback, useMemo, useRef } from 'react'
import type { BulkKeyEntry, LiveKeymap } from '../../hooks/useKeyboard'
import { useLatestRef } from '../../hooks/use-latest-ref'
import { sameSlot, type KeySwapSlot } from '../keyboard/key-slot'
import type { UseKeymapHistoryReturn, SingleHistoryEntry } from './useKeymapHistory'
import { applyKeymapBatch } from './apply-keymap-batch'
import type { KeymapWriteGuard } from './use-keymap-write-guard'
import type { PopoverState } from './keymap-editor-types'

export interface UseKeymapKeySwapOptions {
  /** The keycodes as of the last write that resolved (`useKeyboard`'s `readKeymap`),
   *  so a drop right after a pick lands swaps the picked keycode. */
  readKeymap: () => LiveKeymap
  currentLayer: number
  /** The editor's setters; both wait for an unlock before writing a reset
   *  keycode to a locked keyboard. */
  onSetKeysBulk: (entries: BulkKeyEntry[]) => Promise<void>
  onSetEncoder: (layer: number, idx: number, dir: number, keycode: number) => Promise<void>
  history: Pick<UseKeymapHistoryReturn, 'push'>
  /** `use-keymap-write-guard.ts`' multi-slot guard: a swap that starts
   *  while any other keymap write runs (paste, undo/redo, or a single-slot
   *  write still landing) is dropped. */
  runCopy: KeymapWriteGuard['runCopy']
  /** The editor's selection epoch (`useKeymapSelectionHandlers.ts`'
   *  `popoverAdvanceEpochRef`), bumped on every change to the selected key
   *  or encoder and the popover. */
  getSelectionEpoch: () => number
  /** Clears the selection and closes the popover; called once a write
   *  landed, unless the selection changed after the drop. */
  onDeselect: () => void
  /** The open popover, if any. */
  popoverState: PopoverState | null
  /** Closes the popover, leaving the selection. */
  closePopover: () => void
  /** Flashes the written slots. */
  onSwapped: (entries: SingleHistoryEntry[]) => void
}

export interface KeymapKeySwap {
  /** A press that may become a drag: fixes the layer the drop writes to. */
  onPress: () => void
  onSwap: (from: KeySwapSlot, to: KeySwapSlot) => Promise<void>
}

function readSlot(live: LiveKeymap, layer: number, slot: KeySwapSlot): number {
  return slot.kind === 'key'
    ? live.keymap.get(`${layer},${slot.row},${slot.col}`) ?? 0
    : live.encoderLayout.get(`${layer},${slot.idx},${slot.dir}`) ?? 0
}

function historyEntry(layer: number, slot: KeySwapSlot, oldKeycode: number, newKeycode: number): SingleHistoryEntry {
  return slot.kind === 'key'
    ? { kind: 'key', layer, row: slot.row, col: slot.col, oldKeycode, newKeycode }
    : { kind: 'encoder', layer, idx: slot.idx, dir: slot.dir, oldKeycode, newKeycode }
}

export function useKeymapKeySwap(options: UseKeymapKeySwapOptions): KeymapKeySwap {
  // Read at the drop, not when the drag started, so the swap uses the
  // keycodes as they are at that moment. Also keeps both callbacks stable
  // for the memoized keyboard widget.
  const latestRef = useLatestRef(options)
  // Taken at the press, not at the drag start: a hover can still switch the
  // layer (an auto-switching preview) before the drag threshold.
  const pressLayerRef = useRef<number | null>(null)

  const onPress = useCallback(() => {
    pressLayerRef.current = latestRef.current.currentLayer
  }, [latestRef])

  // A popover opened on a swapped slot while the swap was writing still
  // holds the keycode from before the swap, and a confirm in it would write
  // that keycode back over the swap. The popover edits the editor's current
  // layer, so one on the same position of another layer is left open.
  const closeStalePopover = useCallback((landed: SingleHistoryEntry[]) => {
    const { popoverState, closePopover, currentLayer } = latestRef.current
    if (landed.some((e) => e.layer === currentLayer && sameSlot(popoverState, e))) closePopover()
  }, [latestRef])

  const onSwap = useCallback(async (from: KeySwapSlot, to: KeySwapSlot) => {
    const o = latestRef.current
    const layer = o.currentLayer
    if (pressLayerRef.current !== layer || sameSlot(from, to)) return
    const epoch = o.getSelectionEpoch()
    let landed: SingleHistoryEntry[] = []
    try {
      // Everything happens inside `runCopy`, so a swap it drops leaves the
      // selection alone, and the keycodes are read only once no other write
      // can still change them.
      await o.runCopy(async () => {
        const live = o.readKeymap()
        const fromCode = readSlot(live, layer, from)
        const toCode = readSlot(live, layer, to)
        if (fromCode === toCode) return
        const writes = [historyEntry(layer, from, fromCode, toCode), historyEntry(layer, to, toCode, fromCode)]
        const result = await applyKeymapBatch(writes, (w) => w.newKeycode, o)
        landed = result.landed
        // The writes are not atomic: what landed is one undo step. A swap
        // that landed nothing (e.g. a cancelled unlock) keeps the selection,
        // like a paste, and so does one the user selected or opened a key
        // or encoder during.
        if (landed.length > 0) {
          o.history.push({ kind: 'batch', entries: landed })
          if (o.getSelectionEpoch() === epoch) o.onDeselect()
          else closeStalePopover(landed)
        }
        if (result.failure) throw result.failure.error
      })
    } catch (err) {
      console.error('[keymap] key swap failed:', err)
    }
    if (landed.length > 0) o.onSwapped(landed)
  }, [latestRef, closeStalePopover])

  return useMemo(() => ({ onPress, onSwap }), [onPress, onSwap])
}
