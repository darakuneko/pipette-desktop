// SPDX-License-Identifier: GPL-2.0-or-later

// The keymap editor's side of the View Matrix modal: whether it is open,
// the View Matrix card's Edit that opens it, and the wiring overlay the
// editor's own keymap shows while View Wires is on. The modal's editing
// state lives in the modal itself (`useViewMatrixEditing.ts`).

import { useCallback, useEffect, useMemo, useState } from 'react'
import type { KeyboardLayout } from '../../../shared/kle/types'
import type { ViewMatrixCell } from '../../../shared/types/pipette-settings'
import { usePendingMcpApproval } from '../../mcp/approval-store'
import { buildEffectiveCells } from './view-matrix'

export interface UseViewMatrixModalOptions {
  layout: KeyboardLayout | null
  viewMatrix?: Record<string, ViewMatrixCell>
  /** `PipetteSettings.viewMatrixWires` (`pipette-settings.ts`). */
  viewMatrixWires?: boolean
  matrixMode: boolean
  typingTestMode?: boolean
  /** The app's unlock dialog (`UnlockDialog.tsx`, mounted by
   *  `AppModals.tsx`) is showing. */
  unlockDialogOpen?: boolean
  handleMatrixToggle: () => void
  handleDeselect: () => void
  /** Closes the overlay panel the View Matrix card's Edit sits in. */
  closeOverlayPanel: () => void
}

export interface UseViewMatrixModalReturn {
  open: boolean
  /** The View Matrix card's Edit. */
  openViewMatrix: () => void
  /** The modal's × and Escape, and the editor's keyboard switch. */
  closeViewMatrix: () => void
  /** The wiring overlay for the editor's own keymap — undefined while
   *  View Wires is off. */
  matrixWires?: ReadonlyMap<string, ViewMatrixCell>
}

export function useViewMatrixModal({
  layout, viewMatrix, viewMatrixWires, matrixMode, typingTestMode, unlockDialogOpen,
  handleMatrixToggle, handleDeselect, closeOverlayPanel,
}: UseViewMatrixModalOptions): UseViewMatrixModalReturn {
  const [open, setOpen] = useState(false)

  // Opening forces the Key Tester off and clears the editor's selection;
  // the overlay panel closes and stays closed after the modal.
  const openViewMatrix = useCallback(() => {
    if (matrixMode) handleMatrixToggle()
    handleDeselect()
    closeOverlayPanel()
    setOpen(true)
  }, [matrixMode, handleMatrixToggle, handleDeselect, closeOverlayPanel])

  const closeViewMatrix = useCallback(() => setOpen(false), [])

  // Neither the Key Tester nor the typing test has a place in the modal:
  // whichever way one turns on, the modal closes.
  useEffect(() => {
    if (matrixMode || typingTestMode) setOpen(false)
  }, [matrixMode, typingTestMode])

  // The unlock dialog and the MCP approval (`McpApprovalModal.tsx`) must be
  // seen, and answered when they ask, and the modal would hide or block them (it makes the
  // rest of the page inert and covers it). Every View Matrix change is
  // already saved, so the modal closes whenever either one is up — also
  // when it is opened while one is.
  const mcpApprovalShown = usePendingMcpApproval() !== null
  useEffect(() => {
    if (open && (unlockDialogOpen || mcpApprovalShown)) setOpen(false)
  }, [open, unlockDialogOpen, mcpApprovalShown])

  const matrixWires = useMemo(
    () => (layout && viewMatrixWires ? buildEffectiveCells(layout.keys, viewMatrix) : undefined),
    [layout, viewMatrixWires, viewMatrix],
  )

  return { open, openViewMatrix, closeViewMatrix, matrixWires }
}
