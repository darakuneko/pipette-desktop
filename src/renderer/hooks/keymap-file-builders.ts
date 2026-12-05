// SPDX-License-Identifier: GPL-2.0-or-later
// The keymap.c and PDF exports of a keyboard's state: what the editor's
// export buttons (use-file-generators.ts) and the MCP export_keymap tool
// write.

import type { decodeLayoutOptions } from '../../shared/kle/layout-options'
import type { MacroAction } from '../../shared/macro'
import { generateKeymapC } from '../../shared/keymap-export'
import { generateKeymapPdf } from '../../shared/pdf-export'
import {
  serialize as serializeKeycode,
  serializeForCExport,
  keycodeLabel,
  isMask,
  findOuterKeycode,
  findInnerKeycode,
} from '../../shared/keycodes/keycodes'
import type { KeyboardState } from './keyboard-types'

export type KeymapCSource = Pick<KeyboardState, 'layers' | 'rows' | 'cols' | 'keymap' | 'encoderLayout' | 'encoderCount' | 'definition'>

export function buildKeymapC(keyboard: KeymapCSource): string {
  return generateKeymapC({
    layers: keyboard.layers,
    matrixRows: keyboard.rows,
    matrixCols: keyboard.cols,
    keymap: keyboard.keymap,
    encoderLayout: keyboard.encoderLayout,
    encoderCount: keyboard.encoderCount,
    serializeKeycode: serializeForCExport,
    customKeycodes: keyboard.definition?.customKeycodes,
  })
}

export type KeymapPdfSource = Pick<KeyboardState,
  'layers' | 'layout' | 'keymap' | 'encoderLayout' | 'encoderCount'
  | 'tapDanceEntries' | 'comboEntries' | 'keyOverrideEntries' | 'altRepeatKeyEntries'>

/** The PDF as base64. */
export function buildKeymapPdf(
  keyboard: KeymapPdfSource,
  deviceName: string,
  layoutOptions: ReturnType<typeof decodeLayoutOptions>,
  macros: MacroAction[][] | undefined,
): string {
  return generateKeymapPdf({
    deviceName,
    layers: keyboard.layers,
    keys: keyboard.layout?.keys ?? [],
    keymap: keyboard.keymap,
    encoderLayout: keyboard.encoderLayout,
    encoderCount: keyboard.encoderCount,
    layoutOptions,
    serializeKeycode,
    keycodeLabel,
    isMask,
    findOuterKeycode,
    findInnerKeycode,
    tapDance: keyboard.tapDanceEntries,
    combo: keyboard.comboEntries,
    keyOverride: keyboard.keyOverrideEntries,
    altRepeatKey: keyboard.altRepeatKeyEntries,
    macros,
  })
}
