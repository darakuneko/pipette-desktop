// SPDX-License-Identifier: GPL-2.0-or-later
// How the macros of a vial-gui `.vil` file differ from Pipette's: they can
// hold text that Pipette's macros do not.

import { macroTextWithoutInvalid } from './macro'

/** `macros` without the text characters a macro cannot type, and the numbers
 *  of the macros that had any. */
export function withoutInvalidMacroText(macros: unknown[][]): { macros: unknown[][]; changed: number[] } {
  const changed: number[] = []
  const cleaned = macros.map((macro, index) => {
    if (!Array.isArray(macro)) return macro
    let found = false
    const actions = macro.flatMap((action): unknown[] => {
      if (!Array.isArray(action) || action[0] !== 'text' || typeof action[1] !== 'string') return [action]
      const text = macroTextWithoutInvalid(action[1])
      if (text === action[1]) return [action]
      found = true
      return text === '' ? [] : [['text', text]]
    })
    if (!found) return macro
    changed.push(index)
    return actions
  })
  return { macros: cleaned, changed }
}
