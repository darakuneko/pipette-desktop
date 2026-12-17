// SPDX-License-Identifier: GPL-2.0-or-later

import { useCallback, useEffect, useId, useMemo, useRef, useState, type KeyboardEvent as ReactKeyboardEvent } from 'react'
import { ChevronUp } from 'lucide-react'
import { AnchoredPopover } from './ui/AnchoredPopover'
import { ICON_XS, PACK_TYPE_TAG_WRITABLE, PACK_TYPE_TAG_VIEW } from '../constants/ui-tokens'

export interface UpwardSelectOption {
  id: string
  name: string
  /**
   * Optional short trailing tag rendered right-aligned next to the name
   * (e.g. "Write" / "View" for Key Label packs — see
   * `useKeyLabelLookup.isKeymapWritable`). Absent for options that carry
   * no such metadata; the row then renders exactly as it did before this
   * field existed (name only).
   *
   * Colors come from `PACK_TYPE_TAG_WRITABLE`/`PACK_TYPE_TAG_VIEW`
   * (ui-tokens.ts), shared with the Key Labels modal's row type label.
   */
  tag?: { label: string; variant: 'accent' | 'secondary' }
}

interface Props {
  value: string
  onChange: (value: string) => void
  options: UpwardSelectOption[]
  'aria-label': string
  /**
   * Overrides the closed trigger's label without touching the dropdown
   * options. Used by the Keyboard Layout select to hide the built-in
   * QWERTY entry's "(Default)" suffix on the trigger while keeping
   * "QWERTY (Default)" in the option list — see
   * `QuickSettingsSelects.tsx`'s `layoutTriggerName`.
   */
  triggerName?: string
  /** Disables the trigger; a list open when this turns on closes. */
  disabled?: boolean
  /** `data-testid` of the trigger; the list takes `${testId}-listbox`. */
  testId?: string
}

/** Keys the trigger handles itself (select-only combobox): their `keydown`
 *  default is cancelled, and they keep propagating. Escape is handled apart
 *  (see `handleKeyDown`); Tab moves focus on. */
const HANDLED_KEYS = new Set(['ArrowDown', 'ArrowUp', 'Home', 'End', 'Enter', ' '])

const optionId = (baseId: string, index: number): string => `${baseId}-option-${index}`

/**
 * A select-only combobox whose list opens upward. Focus stays on the
 * trigger; `aria-activedescendant` names the active option while the list
 * is open. Closed, ArrowDown / ArrowUp / Enter / Space open it on the
 * current value (the first option when the value is blank or not listed),
 * Home / End open it on the first / last option. Open, the arrows move,
 * Home / End jump, Enter / Space pick and close, Escape and Tab close.
 * Auto-repeated Enter / Space do nothing. A click that opens it focuses the
 * trigger (WebKit on macOS does not focus a clicked button), so the keys
 * and the blur-close work after a mouse open too. Losing focus closes it,
 * so one list is open at a time; the options take the press on mousedown
 * (primary button only) and cancel it, so the trigger keeps focus through
 * a pick.
 */
export function UpwardSelect({
  value, onChange, options, 'aria-label': ariaLabel, triggerName,
  disabled = false, testId,
}: Props) {
  const [open, setOpen] = useState(false)
  // A list open when the trigger turns disabled closes. Set during render,
  // so no frame shows it open on a disabled trigger.
  if (open && disabled) setOpen(false)
  const [activeIndex, setActiveIndex] = useState(0)
  const triggerRef = useRef<HTMLButtonElement>(null)
  const baseId = useId()
  const listboxId = `${baseId}-listbox`
  const handleClose = useCallback(() => setOpen(false), [])

  const selectedIndex = useMemo(() => options.findIndex((o) => o.id === value), [options, value])
  const lastIndex = options.length - 1
  const activeInRange = Math.min(activeIndex, Math.max(lastIndex, 0))

  // Only opening and the keys scroll the active option into view: scrolling
  // on hover would move the list under the pointer and hover the next row.
  // The list is portaled, so the option is looked up by its id.
  const scrollToActiveRef = useRef(false)
  useEffect(() => {
    if (!open || !scrollToActiveRef.current) return
    scrollToActiveRef.current = false
    document.getElementById(optionId(baseId, activeInRange))?.scrollIntoView?.({ block: 'nearest' })
  }, [open, activeInRange, baseId])

  const moveActive = useCallback((index: number) => {
    scrollToActiveRef.current = true
    setActiveIndex(index)
  }, [])

  const openList = useCallback((index = Math.max(selectedIndex, 0)) => {
    moveActive(index)
    setOpen(true)
  }, [moveActive, selectedIndex])

  const pick = useCallback((index: number) => {
    const option = options[index]
    if (option) onChange(option.id)
    setOpen(false)
  }, [options, onChange])

  const handleKeyDown = (e: ReactKeyboardEvent<HTMLButtonElement>): void => {
    if (e.nativeEvent.isComposing) return
    if (e.key === 'Tab') { setOpen(false); return }
    // An open list owns Escape: it closes, and no other Escape handler acts
    // on the press — window listeners such as the editor's picker-selection
    // clear (`KeymapEditor.tsx`) never see it, and a modal's capture-phase
    // close (`useEscapeCloseCapture`, `useEscapeClose.ts`) steps aside for an
    // open combobox inside the modal it names. A closed select leaves Escape
    // alone.
    if (e.key === 'Escape') {
      if (!open) return
      e.preventDefault()
      e.stopPropagation()
      setOpen(false)
      return
    }
    if (!HANDLED_KEYS.has(e.key)) return
    // Cancels the native click a button fires for Enter (Space: see keyup).
    // Window listeners that act on Enter check `defaultPrevented` (the
    // picker's Enter-to-confirm, `TabbedKeycodes.tsx`).
    e.preventDefault()
    // A held Enter / Space would open the list and then pick at once (a
    // blank value commits the first option); only the arrows auto-repeat.
    if (e.repeat && (e.key === 'Enter' || e.key === ' ')) return
    if (!open) {
      if (e.key === 'Home') openList(0)
      else if (e.key === 'End') openList(Math.max(lastIndex, 0))
      else openList()
      return
    }
    switch (e.key) {
      case 'ArrowDown': moveActive(Math.max(Math.min(activeInRange + 1, lastIndex), 0)); break
      case 'ArrowUp': moveActive(Math.max(activeInRange - 1, 0)); break
      case 'Home': moveActive(0); break
      case 'End': moveActive(Math.max(lastIndex, 0)); break
      default: pick(activeInRange)
    }
  }

  const currentName = useMemo(
    () => triggerName ?? options.find((o) => o.id === value)?.name ?? value,
    [options, value, triggerName],
  )

  // A tagged list caps its width so long names truncate instead of
  // pushing the tag column out of alignment (see UpwardSelect.test.tsx
  // and the Keyboard Layout select in QuickSettingsSelects.tsx). Left
  // untouched for every other call site (language/theme/basic-view
  // selects) so their existing grow-to-fit sizing is unaffected.
  const hasTags = useMemo(() => options.some((o) => o.tag != null), [options])

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        role="combobox"
        aria-label={ariaLabel}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={listboxId}
        aria-activedescendant={open && options.length > 0 ? optionId(baseId, activeInRange) : undefined}
        disabled={disabled}
        data-testid={testId}
        className="flex min-w-16 items-center gap-1 rounded border border-edge bg-surface-alt px-1.5 py-0.5 text-xs text-content-secondary transition-colors hover:text-content focus:border-accent focus:outline-none disabled:opacity-50"
        onClick={() => {
          if (open) { setOpen(false); return }
          triggerRef.current?.focus()
          openList()
        }}
        onKeyDown={handleKeyDown}
        // A button fires its click for Space on keyup; the keydown already acted.
        onKeyUp={(e) => { if (e.key === ' ') e.preventDefault() }}
        onBlur={() => setOpen(false)}
      >
        <span className="min-w-0 flex-1 truncate">{currentName}</span>
        <ChevronUp size={ICON_XS} className={`shrink-0 ${open ? 'opacity-100' : 'opacity-50'}`} />
      </button>
      <AnchoredPopover
        anchorRef={triggerRef}
        open={open}
        onClose={handleClose}
        placement="top"
        align="right"
        matchAnchorWidth
        className={`z-50 max-h-60 overflow-y-auto rounded border border-edge bg-surface py-0.5 shadow-lg ${hasTags ? 'max-w-64' : ''}`}
        role="listbox"
        id={listboxId}
        aria-label={ariaLabel}
        data-testid={testId && `${testId}-listbox`}
        // Keeps the trigger focused (its blur closes the list).
        onMouseDown={(e) => e.preventDefault()}
      >
        {options.map((o, i) => (
          <div
            key={o.id}
            id={optionId(baseId, i)}
            role="option"
            aria-selected={o.id === value}
            className={`flex cursor-pointer items-center gap-2 px-2.5 py-1 text-xs ${optionClass(o.id === value, i === activeInRange)}`}
            onMouseEnter={() => { scrollToActiveRef.current = false; setActiveIndex(i) }}
            onMouseDown={(e) => { if (e.button === 0) pick(i) }}
          >
            <span className="min-w-0 flex-1 truncate">{o.name}</span>
            {o.tag && (
              <span
                className={`shrink-0 whitespace-nowrap text-right ${
                  o.tag.variant === 'accent' ? PACK_TYPE_TAG_WRITABLE : PACK_TYPE_TAG_VIEW
                }`}
              >
                {o.tag.label}
              </span>
            )}
          </div>
        ))}
      </AnchoredPopover>
    </>
  )
}

function optionClass(selected: boolean, active: boolean): string {
  if (selected) return active ? 'bg-accent/20 text-accent' : 'bg-accent/10 text-accent'
  return active ? 'bg-surface-hover text-content' : 'text-content hover:bg-surface-hover'
}
