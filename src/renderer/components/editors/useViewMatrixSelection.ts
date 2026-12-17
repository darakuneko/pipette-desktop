// SPDX-License-Identifier: GPL-2.0-or-later

import { useState, useCallback, useRef } from 'react'
import { posKey } from '../../../shared/kle/pos-key'
import type { ViewMatrixKeyRef } from './view-matrix'

export interface UseViewMatrixSelectionReturn {
  /** Physical positions ("row,col") of the keys selected in the View
   *  Matrix modal — the footer's Row/Col selects act on this set. Empty
   *  when nothing is selected. */
  selectedKeys: Set<string>
  /** Plain click: selects exactly this key, replacing any prior selection. */
  selectKey: (row: number, col: number) => void
  /** Ctrl/Cmd-click: toggles this key in/out of the current selection. */
  toggleKeySelection: (row: number, col: number) => void
  /** Shift-click: adds the contiguous range from the anchor (the last
   *  plain- or Ctrl-clicked key) to this one, in `keyOrder`, to the keys
   *  already selected — as the editor's Shift-range does (`handleKeyClick`
   *  in `useKeymapSelectionHandlers.ts`). With no anchor, or one missing
   *  from `keyOrder`, it selects just this key. */
  extendSelection: (row: number, col: number, keyOrder: readonly ViewMatrixKeyRef[]) => void
  clearSelection: () => void
}

/**
 * The View Matrix modal's key selection (`ViewMatrixModal.tsx`). Lives in
 * the modal, which mounts only while it is open, so each open starts with
 * nothing selected and a click re-renders only the modal. Holds no
 * `viewMatrix` data (no vial-gui reference — this is a Pipette-original
 * feature).
 */
export function useViewMatrixSelection(): UseViewMatrixSelectionReturn {
  const [selectedKeys, setSelectedKeys] = useState<Set<string>>(new Set())
  // Anchor for Shift-range selection — the counterpart of
  // `selectionAnchor` in `useKeymapMultiSelect.ts`, kept local since the
  // modal's selection is its own concern.
  const anchorRef = useRef<{ row: number; col: number } | null>(null)

  const clearSelection = useCallback(() => {
    setSelectedKeys((prev) => prev.size === 0 ? prev : new Set())
    anchorRef.current = null
  }, [])

  const selectKey = useCallback((row: number, col: number) => {
    setSelectedKeys(new Set([posKey(row, col)]))
    anchorRef.current = { row, col }
  }, [])

  const toggleKeySelection = useCallback((row: number, col: number) => {
    const key = posKey(row, col)
    setSelectedKeys((prev) => {
      const next = new Set(prev)
      if (next.has(key)) next.delete(key)
      else next.add(key)
      return next
    })
    anchorRef.current = { row, col }
  }, [])

  const extendSelection = useCallback((row: number, col: number, keyOrder: readonly ViewMatrixKeyRef[]) => {
    const anchor = anchorRef.current
    if (!anchor) { selectKey(row, col); return }
    const anchorIdx = keyOrder.findIndex((k) => k.row === anchor.row && k.col === anchor.col)
    const currentIdx = keyOrder.findIndex((k) => k.row === row && k.col === col)
    if (anchorIdx < 0 || currentIdx < 0) { selectKey(row, col); return }
    const start = Math.min(anchorIdx, currentIdx)
    const end = Math.max(anchorIdx, currentIdx)
    setSelectedKeys((prev) => {
      const next = new Set(prev)
      for (let i = start; i <= end; i++) next.add(posKey(keyOrder[i].row, keyOrder[i].col))
      return next
    })
  }, [selectKey])

  return { selectedKeys, selectKey, toggleKeySelection, extendSelection, clearSelection }
}
