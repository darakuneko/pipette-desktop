// SPDX-License-Identifier: GPL-2.0-or-later
// Keymap-C / PDF export generator callbacks fed into useFileIO.

import { useCallback } from 'react'
import type { useKeyboard } from './useKeyboard'
import type { decodeLayoutOptions } from '../../shared/kle/layout-options'
import type { deserializeAllMacros } from '../../shared/macro'
import { buildKeymapC, buildKeymapPdf } from './keymap-file-builders'

interface Params {
  keyboard: ReturnType<typeof useKeyboard>
  deviceName: string
  decodedLayoutOptions: ReturnType<typeof decodeLayoutOptions>
  deserializedMacros: ReturnType<typeof deserializeAllMacros> | undefined
}

export function useFileGenerators({ keyboard, deviceName, decodedLayoutOptions, deserializedMacros }: Params) {
  const keymapCGenerator = useCallback(
    () => buildKeymapC(keyboard),
    [keyboard.layers, keyboard.rows, keyboard.cols, keyboard.keymap, keyboard.encoderLayout, keyboard.encoderCount, keyboard.definition?.customKeycodes],
  )

  const pdfGenerator = useCallback(
    () => buildKeymapPdf(keyboard, deviceName, decodedLayoutOptions, deserializedMacros),
    [deviceName, keyboard.layers, keyboard.layout, keyboard.keymap, keyboard.encoderLayout, keyboard.encoderCount, decodedLayoutOptions,
     keyboard.tapDanceEntries, keyboard.comboEntries, keyboard.keyOverrideEntries, keyboard.altRepeatKeyEntries, deserializedMacros],
  )

  return { keymapCGenerator, pdfGenerator }
}
