// SPDX-License-Identifier: GPL-2.0-or-later
// What the macro editor's actions leave out of the macros as the keyboard
// holds them: data no action stands for, and whether a macro was changed.

import { useState, useCallback, useMemo } from 'react'
import {
  type MacroAction,
  splitMacroBuffer,
  macroShowsAll,
  macroReadsAs,
  isValidMacroText,
} from '../../../shared/macro'

/** The bytes of a note about unshown data, in hex, cut off after 24. */
function unshownHex(bytes: number[]): string {
  const hex = bytes.slice(0, 24).map((b) => b.toString(16).toUpperCase().padStart(2, '0'))
  return `${hex.join(' ')}${bytes.length > 24 ? ' …' : ''}`
}

interface Options {
  macroBuffer: number[]
  macroCount: number
  macros: MacroAction[][]
  activeMacro: number
  vialProtocol: number
}

export function useHeldMacros({ macroBuffer, macroCount, macros, activeMacro, vialProtocol }: Options) {
  const heldBytes = useMemo(() => splitMacroBuffer(macroBuffer, macroCount), [macroBuffer, macroCount])
  // Cleared macros, whose held bytes no longer count.
  const [cleared, setCleared] = useState<ReadonlySet<number>>(() => new Set())
  const clearHeld = useCallback(() => {
    setCleared((prev) => new Set(prev).add(activeMacro))
  }, [activeMacro])
  const restoreHeld = useCallback(() => setCleared(new Set()), [])

  // A macro holding data that no action stands for cannot be edited, only
  // cleared: the note shows its bytes.
  const unshown = useMemo(() => {
    const bytes = heldBytes[activeMacro]
    return bytes && !cleared.has(activeMacro) && !macroShowsAll(bytes, vialProtocol) ? unshownHex(bytes) : null
  }, [heldBytes, activeMacro, cleared, vialProtocol])

  // Text that cannot be typed stops a save only in a changed macro: the
  // others keep their bytes.
  const hasInvalidText = useMemo(
    () => macros.some((macro, i) => {
      if (!macro.some((a) => a.type === 'text' && !isValidMacroText(a.text))) return false
      const bytes = heldBytes[i]
      // A cleared macro is changed, whatever is typed into it again.
      return cleared.has(i) || !bytes || !macroReadsAs(bytes, macro, vialProtocol)
    }),
    [macros, heldBytes, cleared, vialProtocol],
  )

  return { cleared, clearHeld, restoreHeld, unshown, hasInvalidText }
}
