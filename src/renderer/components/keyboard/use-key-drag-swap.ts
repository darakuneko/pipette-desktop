// SPDX-License-Identifier: GPL-2.0-or-later
//
// Drag one key or encoder slot onto another to swap their keycodes. The
// pointer handling lives on `KeyboardWidget`'s root <svg> and finds slots
// through the `data-key-pos` / `data-encoder-pos` attributes the memoized
// key and encoder widgets already carry, so none of them gets a new prop
// and a drag re-renders only the overlay.
//
//   press (left button, no Ctrl/Shift/Meta, on a slot)
//     ──moves more than DRAG_THRESHOLD_PX──▶ dragging (pointer captured)
//     ──release──▶ idle (`onSwap` when released over another slot)
//   dragging ──Escape / pointercancel / lost capture / window blur──▶ idle
//
// The click the browser fires after a drag's release is swallowed, so the
// release never selects a key or deselects through the surrounding pane.

import { useCallback, useEffect, useRef, useState } from 'react'
import { useLatestRef } from '../../hooks/use-latest-ref'
import { sameSlot, slotFromElement, type KeySwapSlot } from './key-slot'

/** Movement that turns a press into a drag; less stays a click. */
const DRAG_THRESHOLD_PX = 4

export interface KeyDragSwapHandlers {
  /** A left press on a slot that may become a drag. */
  onPress: () => void
  /** The press moved past the threshold. */
  onDragStart: () => void
  /** The drag ended, with or without a swap. Runs before `onSwap`. */
  onDragEnd: () => void
  /** Released over `to`, a slot other than `from`. */
  onSwap: (from: KeySwapSlot, to: KeySwapSlot) => void
}

export interface KeyDragState {
  source: KeySwapSlot
  /** The slot under the pointer, or null over anything else. */
  target: KeySwapSlot | null
}

function slotAt(svg: SVGSVGElement, x: number, y: number): KeySwapSlot | null {
  if (typeof document.elementFromPoint !== 'function') return null
  const hit = document.elementFromPoint(x, y)
  return hit && svg.contains(hit) ? slotFromElement(hit) : null
}

export function useKeyDragSwap(handlers: KeyDragSwapHandlers | undefined) {
  const [drag, setDrag] = useState<KeyDragState | null>(null)
  const handlersRef = useLatestRef(handlers)
  const suppressClickRef = useRef(false)
  // Ends the press or drag in progress without a swap.
  const cancelRef = useRef<(() => void) | null>(null)

  const cancel = useCallback(() => { cancelRef.current?.() }, [])
  useEffect(() => cancel, [cancel])
  useEffect(() => { if (!handlers) cancel() }, [handlers, cancel])

  const onPointerDown = useCallback((e: React.PointerEvent<SVGSVGElement>) => {
    suppressClickRef.current = false
    cancelRef.current?.()
    const current = handlersRef.current
    if (!current || e.button !== 0 || e.ctrlKey || e.shiftKey || e.metaKey) return
    const pressed = slotFromElement(e.target as Element)
    if (!pressed) return
    // Non-null names for the listeners below (function declarations keep
    // no narrowing).
    const h: KeyDragSwapHandlers = current
    const source: KeySwapSlot = pressed
    h.onPress()

    const svg = e.currentTarget
    const { pointerId } = e
    const startX = e.clientX
    const startY = e.clientY
    let dragging = false
    let target: KeySwapSlot | null = null

    const retarget = (x: number, y: number): void => {
      const next = slotAt(svg, x, y)
      if (sameSlot(next, target)) return
      target = next
      setDrag({ source, target })
    }

    const stop = (swap: boolean): void => {
      window.removeEventListener('pointermove', onMove)
      window.removeEventListener('pointerup', onUp)
      window.removeEventListener('pointercancel', onCancel)
      window.removeEventListener('blur', onBlur)
      window.removeEventListener('keydown', onKeyDown, true)
      svg.removeEventListener('lostpointercapture', onLostCapture)
      cancelRef.current = null
      if (!dragging) return
      if (svg.hasPointerCapture?.(pointerId)) svg.releasePointerCapture(pointerId)
      setDrag(null)
      // The phase callbacks go to the handlers the press started with, so
      // whoever saw `onDragStart` also sees `onDragEnd`; a swap needs the
      // handlers to still be there.
      h.onDragEnd()
      if (swap && target && !sameSlot(source, target)) handlersRef.current?.onSwap(source, target)
    }

    function onMove(ev: PointerEvent): void {
      if (ev.pointerId !== pointerId) return
      if (!dragging) {
        if (Math.hypot(ev.clientX - startX, ev.clientY - startY) <= DRAG_THRESHOLD_PX) return
        dragging = true
        suppressClickRef.current = true
        // Captured only now, so a plain click keeps its normal targets.
        try { svg.setPointerCapture?.(pointerId) } catch { /* pointer already gone */ }
        svg.addEventListener('lostpointercapture', onLostCapture)
        h.onDragStart()
        target = source
        setDrag({ source, target })
      }
      retarget(ev.clientX, ev.clientY)
    }
    function onUp(ev: PointerEvent): void {
      if (ev.pointerId !== pointerId) return
      if (dragging) target = slotAt(svg, ev.clientX, ev.clientY)
      stop(true)
    }
    function onCancel(ev: PointerEvent): void {
      if (ev.pointerId === pointerId) stop(false)
    }
    // Only the svg's own capture: the event bubbles, and a touch press gives
    // the pressed key an implicit capture that it loses when the svg takes
    // the pointer.
    function onLostCapture(ev: Event): void {
      if (ev.target === svg) stop(false)
    }
    function onBlur(): void { stop(false) }
    // Capture phase on window: runs before the editor's own Escape
    // (deselect), which must not also fire for the key that ends a drag.
    function onKeyDown(ev: KeyboardEvent): void {
      if (ev.key !== 'Escape' || !dragging) return
      ev.preventDefault()
      ev.stopImmediatePropagation()
      stop(false)
    }

    window.addEventListener('pointermove', onMove)
    window.addEventListener('pointerup', onUp)
    window.addEventListener('pointercancel', onCancel)
    window.addEventListener('blur', onBlur)
    window.addEventListener('keydown', onKeyDown, true)
    cancelRef.current = () => stop(false)
  }, [handlersRef])

  const suppressClickAfterDrag = useCallback((e: React.MouseEvent) => {
    if (!suppressClickRef.current) return
    e.stopPropagation()
    e.preventDefault()
  }, [])

  return {
    drag,
    svgHandlers: handlers
      ? { onPointerDown, onClickCapture: suppressClickAfterDrag, onDoubleClickCapture: suppressClickAfterDrag }
      : undefined,
  }
}
