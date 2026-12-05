// SPDX-License-Identifier: GPL-2.0-or-later
// The keyboard's macros as actions: the parsed list the macro editor saved,
// or the device's buffer read; undefined while there is neither.

import { deserializeAllMacros, type MacroAction } from '../../shared/macro'
import type { KeyboardState } from './keyboard-types'

export type MacroSource = Pick<KeyboardState, 'parsedMacros' | 'macroBuffer' | 'macroCount' | 'vialProtocol'>

export function keyboardMacros({ parsedMacros, macroBuffer, macroCount, vialProtocol }: MacroSource): MacroAction[][] | undefined {
  if (parsedMacros) return parsedMacros
  return macroBuffer && macroCount ? deserializeAllMacros(macroBuffer, vialProtocol, macroCount) : undefined
}
