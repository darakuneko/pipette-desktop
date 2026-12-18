// SPDX-License-Identifier: GPL-2.0-or-later

import { useRef, useState, useCallback } from 'react'

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

interface HistoryEntryBase {
  layer: number
  oldKeycode: number
  newKeycode: number
  maskPart?: 'inner' | 'outer'
}

export type SingleHistoryEntry =
  | HistoryEntryBase & { kind: 'key'; row: number; col: number }
  | HistoryEntryBase & { kind: 'encoder'; idx: number; dir: 0 | 1 }

export type HistoryEntry =
  | SingleHistoryEntry
  | {
      kind: 'batch'
      entries: SingleHistoryEntry[]
    }

export interface UseKeymapHistoryReturn {
  /** Push a new entry onto the undo stack. Clears the redo stack. */
  push: (entry: HistoryEntry) => void
  /** Move `entry` (by identity) from the undo stack to the redo stack.
   *  Returns false and changes nothing when `entry` is not on the undo
   *  stack (e.g. `clear` ran while it was being applied). */
  undo: (entry: HistoryEntry) => boolean
  /** Move `entry` (by identity) from the redo stack to the undo stack;
   *  false and no change when it is not on the redo stack. */
  redo: (entry: HistoryEntry) => boolean
  /** The live top of the undo stack, read at call time. */
  topUndo: () => HistoryEntry | null
  /** The live top of the redo stack, read at call time. */
  topRedo: () => HistoryEntry | null
  canUndo: boolean
  canRedo: boolean
  /** The top undo entry as of the last render. */
  peekUndo: HistoryEntry | null
  /** The top redo entry as of the last render. */
  peekRedo: HistoryEntry | null
  /** Clear both stacks. */
  clear: () => void
}

// ---------------------------------------------------------------------------
// Hook
// ---------------------------------------------------------------------------

/**
 * Manages an undo/redo history for keymap edits.
 *
 * Stacks are stored in refs so that `topUndo()` / `topRedo()` read the
 * current stacks even from a callback created in an earlier render. A
 * `version` state counter triggers re-renders for derived values like
 * `canUndo` / `peekUndo`.
 */
export function useKeymapHistory(maxHistory: number): UseKeymapHistoryReturn {
  const undoRef = useRef<HistoryEntry[]>([])
  const redoRef = useRef<HistoryEntry[]>([])
  const [, setVersion] = useState(0)
  const bump = useCallback(() => setVersion((v) => v + 1), [])

  const push = useCallback(
    (entry: HistoryEntry) => {
      const stack = undoRef.current
      stack.push(entry)
      if (stack.length > maxHistory) stack.splice(0, stack.length - maxHistory)
      redoRef.current = []
      bump()
    },
    [maxHistory, bump],
  )

  const move = useCallback((entry: HistoryEntry, from: HistoryEntry[], to: HistoryEntry[]): boolean => {
    const idx = from.lastIndexOf(entry)
    if (idx < 0) return false
    from.splice(idx, 1)
    to.push(entry)
    bump()
    return true
  }, [bump])

  const undo = useCallback((entry: HistoryEntry) => move(entry, undoRef.current, redoRef.current), [move])
  const redo = useCallback((entry: HistoryEntry) => move(entry, redoRef.current, undoRef.current), [move])
  const topUndo = useCallback(() => undoRef.current[undoRef.current.length - 1] ?? null, [])
  const topRedo = useCallback(() => redoRef.current[redoRef.current.length - 1] ?? null, [])

  const clear = useCallback(() => {
    if (undoRef.current.length === 0 && redoRef.current.length === 0) return
    undoRef.current = []
    redoRef.current = []
    bump()
  }, [bump])

  return {
    push,
    undo,
    redo,
    topUndo,
    topRedo,
    canUndo: undoRef.current.length > 0,
    canRedo: redoRef.current.length > 0,
    peekUndo: undoRef.current[undoRef.current.length - 1] ?? null,
    peekRedo: redoRef.current[redoRef.current.length - 1] ?? null,
    clear,
  }
}
