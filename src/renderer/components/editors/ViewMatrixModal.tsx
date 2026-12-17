// SPDX-License-Identifier: GPL-2.0-or-later
//
// View Matrix editing, opened from the View Matrix card's Edit in the
// overlay panel: the keymap with each key's effective (row, col), clicks
// that select keys for the footer's Row/Col selects, and the footer's View
// Wires button and Reset. Every change is saved as it is made; the modal
// closes with its × or Escape.

import { useCallback, useEffect, useRef } from 'react'
import { createPortal } from 'react-dom'
import { useTranslation } from 'react-i18next'
import { useEscapeCloseCapture } from '../../hooks/useEscapeClose'
import { KeyboardPane } from './KeyboardPane'
import { ModalCloseButton } from './ModalCloseButton'
import { ViewMatrixZoomRow } from './keymap-editor-toolbar'
import { ViewMatrixPanel } from './ViewMatrixPanel'
import { useViewMatrixEditing, type UseViewMatrixEditingOptions } from './useViewMatrixEditing'

export interface ViewMatrixModalProps extends UseViewMatrixEditingOptions {
  onClose: () => void
  keycodes: Map<string, string>
  encoderKeycodes: Map<string, [string, string]>
  remappedKeys: Set<string>
  remappedEncoders: Set<string>
  remapLabel?: (qmkId: string) => string
  /** A simulated Key Label pack is active: remapped keys take the
   *  simulated tint (`.remap-simulated` in `style.css`), as on the
   *  editor's keymap surface. */
  remapSimulated: boolean
  layoutOptions: Map<number, number>
  /** The editor's zoom: the modal shares it. */
  scale: number
  onScaleChange?: (delta: number) => void
  /** Takes the focus when the modal is closed from the keyboard: the
   *  overlay menu button, since the card's Edit that opened the modal is in
   *  the panel opening closed. */
  returnFocusRef: React.RefObject<HTMLElement | null>
}

/** Makes every other child of `document.body` inert while mounted — the
 *  editor and the rest of the app leave the Tab order and stop taking
 *  keys, so focus stays in the dialog. Restores only what it set, then,
 *  when `closedFromKeyboardRef` is set, moves the focus to
 *  `returnFocusRef` (an inert element cannot take it). */
function useInertOutside(
  ref: React.RefObject<HTMLElement | null>,
  returnFocusRef: React.RefObject<HTMLElement | null>,
  closedFromKeyboardRef: React.RefObject<boolean>,
): void {
  useEffect(() => {
    const own = ref.current
    if (!own) return
    const made: Element[] = []
    for (const el of Array.from(document.body.children)) {
      if (el === own || el.hasAttribute('inert')) continue
      el.setAttribute('inert', '')
      made.push(el)
    }
    return () => {
      for (const el of made) el.removeAttribute('inert')
      // Only a keyboard user needs the focus put back. After a mouse close
      // it drops to the body: focusing the button would open its Tooltip.
      // Not behind another modal dialog either, where Enter or Space would
      // reach the button. The modal's closes for the unlock dialog and an
      // MCP approval (`use-view-matrix-modal.ts`) never set the flag.
      if (!closedFromKeyboardRef.current || document.querySelector('[aria-modal="true"]')) return
      // Read on close: the button may have re-mounted or gone (typing test).
      const target = returnFocusRef.current
      if (target?.isConnected) target.focus()
    }
  }, [ref, returnFocusRef, closedFromKeyboardRef])
}

export function ViewMatrixModal({
  onClose, keycodes, encoderKeycodes, remappedKeys, remappedEncoders, remapLabel, remapSimulated,
  layoutOptions, scale, onScaleChange, returnFocusRef, ...editingOptions
}: ViewMatrixModalProps): JSX.Element {
  const { t } = useTranslation()
  const { selectedKeys, labelOverrides, keyColors, matrixWires, onKeyClick, onDeselect, panel } =
    useViewMatrixEditing(editingOptions)
  // Capture phase, so the modal's Escape wins over the editor's own Escape
  // handlers (the picker selection clear in `KeymapEditor.tsx`). Escape in
  // the zoom percentage input is left to it (it cancels the draft). An open
  // Row/Col list in the dialog takes the Escape itself (`UpwardSelect.tsx`),
  // and the next Escape closes the modal.
  const closedFromKeyboardRef = useRef(false)
  const closeFromEscape = useCallback(() => {
    closedFromKeyboardRef.current = true
    onClose()
  }, [onClose])
  const dialogRef = useRef<HTMLDivElement>(null)
  useEscapeCloseCapture(closeFromEscape, true, true, dialogRef)
  const backdropRef = useRef<HTMLDivElement>(null)
  useInertOutside(backdropRef, returnFocusRef, closedFromKeyboardRef)

  // Portaled to document.body like the other editor modals. Backdrop clicks
  // do not close it (a stray click beside the keymap would end the
  // editing); they also stay out of the editor, whose row click deselects
  // the selected key. z-50, the Tooltip bubble's layer: the bubbles of the
  // modal's own zoom buttons and the footer's Row/Col lists (also z-50,
  // portaled to the body) mount after it, so they draw above it and stay
  // out of `useInertOutside`'s sweep, which runs once on mount.
  return createPortal(
    <div
      ref={backdropRef}
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/50"
      onClick={(e) => e.stopPropagation()}
    >
      <div
        ref={dialogRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby="view-matrix-title"
        className="flex h-modal-90vh w-full max-w-modal-vw flex-col rounded-2xl border border-edge bg-surface-alt shadow-xl"
        data-testid="view-matrix-modal"
      >
        <div className="flex items-center justify-between border-b border-edge px-5 pt-4 pb-3">
          <h2 id="view-matrix-title" className="text-lg font-bold text-content">{t('editor.viewMatrix.label')}</h2>
          {/* A click from Enter or Space carries `detail` 0; a mouse click
              counts its presses. */}
          <ModalCloseButton testid="view-matrix-close" autoFocus
            onClick={(e) => { closedFromKeyboardRef.current = e.detail === 0; onClose() }} />
        </div>
        <div className={`flex min-h-0 flex-1 overflow-auto px-5 py-4${remapSimulated ? ' remap-simulated' : ''}`}>
          <div className="m-auto flex flex-col items-center gap-2">
            <KeyboardPane
              paneId="primary" isActive={true} keys={editingOptions.keys}
              keycodes={keycodes} encoderKeycodes={encoderKeycodes}
              selectedKey={null} selectedEncoder={null} selectedMaskPart={false} selectedKeycode={null}
              remappedKeys={remappedKeys} remappedEncoders={remappedEncoders} remapLabel={remapLabel}
              multiSelectedKeys={selectedKeys} layoutOptions={layoutOptions} scale={scale}
              labelOverrides={labelOverrides} keyColors={keyColors} matrixWires={matrixWires}
              onKeyClick={onKeyClick} onDeselect={onDeselect}
            />
            <ViewMatrixZoomRow scale={scale} onScaleChange={onScaleChange} />
          </div>
        </div>
        <div className="border-t border-edge px-5 py-3">
          <ViewMatrixPanel {...panel} />
        </div>
      </div>
    </div>,
    document.body,
  )
}
