// SPDX-License-Identifier: GPL-2.0-or-later

import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import type { CSSProperties, HTMLAttributes, ReactNode, RefObject } from 'react'

/**
 * Headless popover that renders into `document.body` so it can escape
 * ancestor `overflow: auto/clip/hidden` containers. Coordinates are
 * computed against `anchorRef`'s `getBoundingClientRect()` and the
 * popover follows scroll / resize while open — same pattern as
 * `Tooltip.tsx`. Use this for click-toggled menus where the trigger
 * lives inside a horizontally-scrollable row (e.g. the Analyze filter
 * bar) and the menu must not be clipped.
 *
 * Controlled: the consumer owns `open` state. `onClose` fires on
 * outside click (not on anchor, not on popover) and on Escape — the
 * consumer is expected to flip `open` to false and run any extra
 * cleanup (e.g. resetting pending state) inside it.
 */

const DEFAULT_OFFSET_PX = 4

export interface AnchoredPopoverProps
  extends Omit<HTMLAttributes<HTMLDivElement>, 'style'> {
  anchorRef: RefObject<HTMLElement | null>
  open: boolean
  onClose: () => void
  /** Vertical gap between the anchor edge and the popover edge. */
  offset?: number
  /** `'bottom'` (default) opens below the anchor; `'top'` opens above. */
  placement?: 'bottom' | 'top'
  /** `'left'` (default) aligns popover left edge to anchor left; `'right'` aligns right edges. */
  align?: 'left' | 'right'
  /** If true, popover min-width matches the anchor's width. */
  matchAnchorWidth?: boolean
  children: ReactNode
}

export interface AnchoredPosition {
  top: number
  left?: number
  right?: number
  bottom?: number
  minWidth?: number
}

export interface AnchoredPositionOptions {
  offset?: number
  placement?: 'bottom' | 'top'
  align?: 'left' | 'right'
  matchAnchorWidth?: boolean
  /** Pins the popover's right and bottom edges to this element's
   *  (`placement: 'bottom'` only; overrides `align`), so it stays inside
   *  that element below the anchor. `AnchoredPopover` doesn't take it: its
   *  style reads a set `bottom` as `placement: 'top'`. */
  boundRef?: RefObject<HTMLElement | null>
}

/** Viewport coordinates (for `position: fixed`) that put a popover against
 *  `anchorRef`, kept current while `open`. Shared by `AnchoredPopover` and
 *  popovers that manage their own mounting and dismissal. */
export function useAnchoredPosition(
  anchorRef: RefObject<HTMLElement | null>,
  open: boolean,
  { offset = DEFAULT_OFFSET_PX, placement = 'bottom', align = 'left', matchAnchorWidth = false, boundRef }: AnchoredPositionOptions = {},
): AnchoredPosition {
  const [position, setPosition] = useState<AnchoredPosition>({ top: 0, left: 0 })

  // Position is computed before paint so the first frame lands at the
  // trigger (no flash at last-known coords). The same effect attaches
  // scroll (capture: true so inner scroll containers fire too) and
  // resize listeners so the popover follows the trigger while its
  // container scrolls (e.g. the Analyze filter row). Bail out via prev-equals
  // check so unrelated scroll events don't schedule a no-op re-render.
  useLayoutEffect(() => {
    if (!open) return
    const updatePosition = (): void => {
      const anchor = anchorRef.current
      if (!anchor) return
      const rect = anchor.getBoundingClientRect()
      const bound = placement === 'bottom' ? boundRef?.current?.getBoundingClientRect() : undefined
      const x = bound ? { right: window.innerWidth - bound.right, bottom: window.innerHeight - bound.bottom }
        : align === 'right' ? { right: window.innerWidth - rect.right }
        : { left: rect.left }
      const widthHint = matchAnchorWidth ? { minWidth: rect.width } : {}
      // Annotated so both placement branches share one shape — otherwise
      // the spread-built union lacks `bottom` on the non-'top' branch and
      // the prev-equals check below can't read it.
      const next: AnchoredPosition =
        placement === 'top'
          ? { top: 0, bottom: window.innerHeight - rect.top + offset, ...x, ...widthHint }
          : { top: rect.bottom + offset, ...x, ...widthHint }
      setPosition((prev) =>
        prev.top === next.top && prev.left === next.left && prev.right === next.right && prev.bottom === next.bottom && prev.minWidth === next.minWidth ? prev : next,
      )
    }
    updatePosition()
    window.addEventListener('scroll', updatePosition, true)
    window.addEventListener('resize', updatePosition)
    return () => {
      window.removeEventListener('scroll', updatePosition, true)
      window.removeEventListener('resize', updatePosition)
    }
  }, [open, anchorRef, offset, placement, align, matchAnchorWidth, boundRef])

  return position
}

export function AnchoredPopover({
  anchorRef,
  open,
  onClose,
  offset = DEFAULT_OFFSET_PX,
  placement = 'bottom',
  align = 'left',
  matchAnchorWidth = false,
  children,
  ...rest
}: AnchoredPopoverProps) {
  const popoverRef = useRef<HTMLDivElement | null>(null)
  const [mounted, setMounted] = useState(false)

  // Defer the createPortal call until after first commit so SSR /
  // pre-mount renders don't crash on `document.body` access.
  useEffect(() => {
    setMounted(true)
  }, [])

  const position = useAnchoredPosition(anchorRef, open, { offset, placement, align, matchAnchorWidth })

  useEffect(() => {
    if (!open) return
    const onMouseDown = (e: MouseEvent): void => {
      const target = e.target as Node | null
      if (target === null) return
      if (anchorRef.current?.contains(target)) return
      if (popoverRef.current?.contains(target)) return
      onClose()
    }
    const onKeyDown = (e: KeyboardEvent): void => {
      if (e.key === 'Escape') onClose()
    }
    window.addEventListener('mousedown', onMouseDown)
    window.addEventListener('keydown', onKeyDown)
    return () => {
      window.removeEventListener('mousedown', onMouseDown)
      window.removeEventListener('keydown', onKeyDown)
    }
  }, [open, anchorRef, onClose])

  if (!open || !mounted || typeof document === 'undefined') return null

  const style: CSSProperties = {
    position: 'fixed',
    left: position.left,
    right: position.right,
    minWidth: position.minWidth,
    ...(position.bottom !== undefined ? { bottom: position.bottom } : { top: position.top }),
  }

  return createPortal(
    <div ref={popoverRef} style={style} {...rest}>
      {children}
    </div>,
    document.body,
  )
}
