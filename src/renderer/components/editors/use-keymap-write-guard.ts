// SPDX-License-Identifier: GPL-2.0-or-later
//
// Keeps the keymap editor's history-pushing writes from overlapping. Two
// kinds exist:
// - multi-slot writes (paste, drag to swap, and undo/redo through
//   `use-keymap-history-actions.ts`) run through `runCopy`, one at a time;
// - single-slot writes (picker pick, popover confirms, modifier mask) run
//   through `runSingleWrite`, and may overlap each other.
// A write of one kind that starts while the other kind runs is ignored and
// does nothing at all, so a swap never reads a keycode that a pending
// single write is about to change, and an undo never applies while an
// entry it does not know about is about to be pushed. Both resolve to
// whether `fn` ran; `canWrite` answers the same question up front, for a
// caller that must not change its own state for a write that would be
// ignored.

import { useCallback, useMemo, useRef } from 'react'

export interface KeymapWriteGuard {
  /** Runs a multi-slot write; ignored while any write is in flight. */
  runCopy: (fn: () => Promise<void>) => Promise<boolean>
  /** Runs a single-slot write; ignored while a multi-slot write runs. */
  runSingleWrite: (fn: () => Promise<void>) => Promise<boolean>
  /** Whether a write of that kind would run if it started now. */
  canWrite: (kind: 'copy' | 'single') => boolean
}

export function useKeymapWriteGuard(): KeymapWriteGuard {
  const busyRef = useRef(false)
  const singleWritesRef = useRef(0)

  const canWrite = useCallback((kind: 'copy' | 'single') => (
    !busyRef.current && (kind === 'single' || singleWritesRef.current === 0)
  ), [])

  const runCopy = useCallback(async (fn: () => Promise<void>) => {
    if (!canWrite('copy')) return false
    busyRef.current = true
    try { await fn() } finally { busyRef.current = false }
    return true
  }, [canWrite])

  const runSingleWrite = useCallback(async (fn: () => Promise<void>) => {
    if (!canWrite('single')) return false
    singleWritesRef.current++
    try { await fn() } finally { singleWritesRef.current-- }
    return true
  }, [canWrite])

  return useMemo(() => ({ runCopy, runSingleWrite, canWrite }), [runCopy, runSingleWrite, canWrite])
}
