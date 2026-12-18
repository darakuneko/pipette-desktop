// SPDX-License-Identifier: GPL-2.0-or-later

import { useCallback, useMemo, useEffect } from 'react'
import type { BulkKeyEntry } from '../../hooks/useKeyboard'
import { applyKeymapBatch } from './apply-keymap-batch'
import type { KeymapWriteGuard } from './use-keymap-write-guard'
import type { PopoverState } from './keymap-editor-types'
import type { UseKeymapHistoryReturn, SingleHistoryEntry, HistoryEntry } from './useKeymapHistory'

/** Why applying one undo/redo step failed; `null` means it succeeded.
 *  `landed: true` means at least one of the entry's device writes reached
 *  the device (and state) before the failure, so the undo/redo trail for
 *  that entry can no longer be trusted and must be discarded rather than
 *  retried. */
interface ApplyHistoryFailure {
  landed: boolean
  error: unknown
}

/** A key or encoder position to match a history entry against — shared by
 *  the popover's top-only undo/redo and the keyboard's middle-click undo,
 *  so both read the exact same matching rule. */
type HistoryMatchPosition =
  | { kind: 'key'; row: number; col: number }
  | { kind: 'encoder'; idx: number; dir: number }

/** `PopoverState`'s position fields in `HistoryMatchPosition` shape. */
function popoverPosition(popoverState: PopoverState | null): HistoryMatchPosition | null {
  if (!popoverState) return null
  return popoverState.kind === 'key'
    ? { kind: 'key', row: popoverState.row, col: popoverState.col }
    : { kind: 'encoder', idx: popoverState.idx, dir: popoverState.dir }
}

/** Match a history entry against a position, returning the keycode if matched. */
function matchEntryAtPosition(
  position: HistoryMatchPosition | null,
  entry: HistoryEntry | null,
  currentLayer: number,
  field: 'oldKeycode' | 'newKeycode',
): number | undefined {
  if (!position || !entry || entry.kind === 'batch') return undefined
  if (position.kind === 'key' && entry.kind === 'key' && entry.layer === currentLayer && entry.row === position.row && entry.col === position.col) return entry[field]
  if (position.kind === 'encoder' && entry.kind === 'encoder' && entry.layer === currentLayer && entry.idx === position.idx && entry.dir === position.dir) return entry[field]
  return undefined
}

export interface UseKeymapHistoryActionsOptions {
  history: UseKeymapHistoryReturn
  popoverState: PopoverState | null
  currentLayer: number
  onSetKey: (layer: number, row: number, col: number, keycode: number) => Promise<void>
  onSetKeysBulk: (entries: BulkKeyEntry[]) => Promise<void>
  onSetEncoder: (layer: number, idx: number, dir: number, keycode: number) => Promise<void>
  /** Fires the "flash" visual (see `useKeyFlash`) for the positions an
   *  undo/redo just touched. Contract: called only after ALL of that
   *  entry's device writes have succeeded AND that entry has been moved to
   *  the other stack (`history.undo(entry)` / `history.redo(entry)`) —
   *  never on a failed apply, never before the move, and not at all when
   *  the entry left the stack while it was being applied. An exception thrown by this
   *  callback must not retroactively mark the undo/redo as failed, so it
   *  is invoked after `handleUndo`/`handleRedo`'s own try/finally has
   *  already run to completion. Receives the normalized entry list
   *  (`entry.kind === 'batch' ? entry.entries : [entry]`). */
  onHistoryApplied?: (entries: SingleHistoryEntry[]) => void
  /** Reads the current popover-advance epoch (see
   *  `useKeymapSelectionHandlers`'s `popoverAdvanceEpochRef`) without
   *  incrementing it — this hook only ever needs to snapshot it, never
   *  bump it, so the ref itself is deliberately not handed over here. */
  getPopoverEpoch: () => number
  /** Closes the popover only if `epoch` still matches the current epoch —
   *  a no-op otherwise (a newer selection/write already took over in the
   *  meantime). Bumping the epoch on close is the state owner's job, not
   *  this hook's — see the controller comment above. */
  closePopoverIfEpochMatches: (epoch: number) => void
  /** `runCopy` of the editor's write guard (`use-keymap-write-guard.ts`,
   *  `useKeymapWriteGuard`). An undo/redo applies its writes through it, so
   *  it does nothing while a paste, a swap, another undo/redo or a
   *  single-slot write (picker pick, popover confirm) runs, and none of
   *  those starts while it applies. */
  runCopy: KeymapWriteGuard['runCopy']
}

export function useKeymapHistoryActions({
  history,
  popoverState,
  currentLayer,
  onSetKey,
  onSetKeysBulk,
  onSetEncoder,
  onHistoryApplied,
  getPopoverEpoch,
  closePopoverIfEpochMatches,
  runCopy,
}: UseKeymapHistoryActionsOptions) {
  // --- History-derived popover undo ---
  const popoverUndoKeycode = useMemo(
    () => matchEntryAtPosition(popoverPosition(popoverState), history.peekUndo, currentLayer, 'oldKeycode'),
    [popoverState, currentLayer, history.peekUndo],
  )

  // --- Undo / redo ---
  const applyHistoryEntry = useCallback(async (entry: HistoryEntry, isUndo: boolean): Promise<ApplyHistoryFailure | null> => {
    if (entry.kind === 'batch') {
      const items = isUndo ? [...entry.entries].reverse() : entry.entries
      const { landed, failure } = await applyKeymapBatch(
        items, (e) => (isUndo ? e.oldKeycode : e.newKeycode), { onSetKeysBulk, onSetEncoder },
      )
      return failure && { landed: landed.length > 0, error: failure.error }
    }
    const code = isUndo ? entry.oldKeycode : entry.newKeycode
    try {
      if (entry.kind === 'key') await onSetKey(entry.layer, entry.row, entry.col, code)
      else await onSetEncoder(entry.layer, entry.idx, entry.dir, code)
    } catch (error) {
      return { landed: false, error }
    }
    return null
  }, [onSetKey, onSetKeysBulk, onSetEncoder])

  // Undo and redo differ only in direction (which stack to read/commit,
  // and which side of the entry `applyHistoryEntry` restores) — shared here
  // instead of duplicating the guard/apply/commit/notify sequence twice.
  // The entry is the live stack top (`topUndo` / `topRedo`), not the
  // render-time `peekUndo` / `peekRedo`, so a handler from an earlier render
  // cannot apply an entry that was already undone. `expected` is the entry a
  // caller matched against (the popover's Undo/Redo, middle-click undo): the
  // step does nothing when the live top is a different entry.
  const runHistoryStep = useCallback(async (isUndo: boolean, expected?: HistoryEntry | null) => {
    // Set inside `runCopy`'s callback; stays null when the guard drops the
    // step or the live top is not the expected entry.
    let step = null as { entry: HistoryEntry; epoch: number; failure: ApplyHistoryFailure | null } | null
    await runCopy(async () => {
      const entry = isUndo ? history.topUndo() : history.topRedo()
      if (!entry || (expected !== undefined && entry !== expected)) return
      // Snapshot the epoch before the device writes below — which, for a
      // batch entry, run as a sequence of awaited HID calls and can take
      // long enough for the user to open a different popover in the
      // meantime. The write guard only holds off other keymap writes; it
      // does nothing to stop that other popover from opening.
      // Re-checking the epoch here before closing the popover keeps this
      // consistent with the other popover write handlers, which all live in
      // useKeymapSelectionHandlers.ts (`resolvePopoverConfirm`,
      // `tryAdvancePopover`, `applySelectionChange`): a stale completion
      // must never clobber something newer.
      const epoch = getPopoverEpoch()
      step = { entry, epoch, failure: await applyHistoryEntry(entry, isUndo) }
    })
    if (!step) return
    const { entry, epoch, failure } = step
    if (failure) {
      // A step that landed only some of its writes leaves the rest of the
      // stack describing keycodes the device no longer has, so the whole
      // trail is dropped rather than replayed later — the same "the undo
      // trail is no longer trustworthy" rule the Key Label rewrite
      // follows. A step that landed nothing (e.g. a cancelled unlock)
      // stays put so it can simply be retried.
      if (failure.landed) history.clear()
      throw failure.error
    }
    // Commit the applied entry by identity: the stack can change while the
    // writes land (a Key Label rewrite, which the write guard does not
    // hold off, clears it), and then the entry is gone and nothing moves.
    const committed = isUndo ? history.undo(entry) : history.redo(entry)
    if (!committed) return
    closePopoverIfEpochMatches(epoch)
    // A failed apply returns (rather than throws) an `ApplyHistoryFailure`,
    // which is handled above: `history.clear()` when it landed, then a
    // rethrow — both happen before the commit, the popover close, and this
    // callback. So reaching this line already guarantees the apply and the
    // commit succeeded, and `runCopy` has released the guard; the callback
    // can no longer un-commit the undo/redo. The flash it triggers is purely
    // cosmetic, so a throw from the callback itself is swallowed here
    // rather than rejecting `runHistoryStep`'s promise.
    try {
      onHistoryApplied?.(entry.kind === 'batch' ? entry.entries : [entry])
    } catch {
      // Intentionally ignored — see comment above.
    }
  }, [history, applyHistoryEntry, onHistoryApplied, getPopoverEpoch, closePopoverIfEpochMatches, runCopy])

  const handleUndo = useCallback(() => runHistoryStep(true), [runHistoryStep])
  const handleRedo = useCallback(() => runHistoryStep(false), [runHistoryStep])

  const handlePopoverUndo = useCallback(() => {
    if (popoverUndoKeycode == null) return
    void runHistoryStep(true, history.peekUndo)
  }, [popoverUndoKeycode, runHistoryStep, history.peekUndo])

  // --- History-derived popover redo (top-only) ---
  const popoverRedoKeycode = useMemo(
    () => matchEntryAtPosition(popoverPosition(popoverState), history.peekRedo, currentLayer, 'newKeycode'),
    [popoverState, currentLayer, history.peekRedo],
  )

  const handlePopoverRedo = useCallback(() => {
    if (popoverRedoKeycode == null) return
    void runHistoryStep(false, history.peekRedo)
  }, [popoverRedoKeycode, runHistoryStep, history.peekRedo])

  // --- Middle-click undo (keyboard/encoder widget) — the same top-only
  // match as the popover's Undo button, keyed by the clicked position
  // instead of the open popover's. `== null` (not truthiness) because a
  // matched old keycode of 0 (KC_NO) is a valid undo target. ---
  const handleKeyAuxUndo = useCallback((pos: { row: number; col: number }) => {
    if (matchEntryAtPosition({ kind: 'key', ...pos }, history.peekUndo, currentLayer, 'oldKeycode') == null) return
    void runHistoryStep(true, history.peekUndo)
  }, [history.peekUndo, currentLayer, runHistoryStep])

  const handleEncoderAuxUndo = useCallback((pos: { idx: number; dir: number }) => {
    if (matchEntryAtPosition({ kind: 'encoder', ...pos }, history.peekUndo, currentLayer, 'oldKeycode') == null) return
    void runHistoryStep(true, history.peekUndo)
  }, [history.peekUndo, currentLayer, runHistoryStep])

  // --- Keyboard shortcuts for undo/redo ---
  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      const target = e.target as Element | null
      if (target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement) return
      if (target?.closest?.('[contenteditable]')) return
      // A modal over the editor owns the keyboard; the keymap behind it
      // must not change.
      if (document.querySelector('[role="dialog"]')) return
      const mod = e.ctrlKey || e.metaKey
      if (!mod) return
      const key = e.key.toLowerCase()
      if (key === 'z' && !e.shiftKey) { e.preventDefault(); void handleUndo(); return }
      if (key === 'z' && e.shiftKey) { e.preventDefault(); void handleRedo(); return }
      if (key === 'y' && !e.shiftKey) { e.preventDefault(); void handleRedo(); return }
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [handleUndo, handleRedo])

  return {
    popoverUndoKeycode,
    handlePopoverUndo,
    popoverRedoKeycode,
    handlePopoverRedo,
    handleUndo,
    handleRedo,
    handleKeyAuxUndo,
    handleEncoderAuxUndo,
  }
}
