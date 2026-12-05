// SPDX-License-Identifier: GPL-2.0-or-later
// MCP tools that write files for the user: save_practice_text (a text for
// the typing test, saved without approval like save_snapshot) and
// export_keymap (the editor's export, whose native save dialog is the
// user's confirmation).

import {
  TYPING_TEST_TEXT_MAX_FILE_BYTES,
  TYPING_TEST_TEXT_MAX_WORDS,
} from '../../../shared/types/typing-test-text-store'
import { decodeLayoutOptions } from '../../../shared/kle/layout-options'
import { deserializeAllMacros } from '../../../shared/macro'
import { buildKeymapC, buildKeymapPdf } from '../../hooks/keymap-file-builders'
import { emitTypingTestTextsChanged } from '../../hooks/useTypingTestTexts'
import { clearFileImportTextCache } from '../../typing-test/word-generator'
import { asArgs, optionalString } from './args'
import { requireWriter, type McpToolContext } from './context'

export const MAX_PRACTICE_TEXT_NAME = 200

const SAVE_ERRORS: Readonly<Record<string, string>> = {
  DUPLICATE_NAME: 'a practice text with this name already exists; choose another name',
  EMPTY_TEXT: 'the text has no words to type',
  TOO_LARGE: `the text is larger than ${TYPING_TEST_TEXT_MAX_FILE_BYTES / (1024 * 1024)} MB`,
  INVALID_NAME: 'the name is not valid',
}

export async function savePracticeText(args: unknown): Promise<unknown> {
  const parsed = asArgs(args)
  const name = optionalString(parsed, 'name')
  if (!name || name.trim() === '' || name.length > MAX_PRACTICE_TEXT_NAME) {
    throw new Error(`name must be 1 to ${MAX_PRACTICE_TEXT_NAME} characters`)
  }
  const text = parsed.text
  if (typeof text !== 'string' || text.trim() === '') throw new Error('text must be a non-empty string')
  // Checked here too, so an oversized text is not sent to the store.
  if (new TextEncoder().encode(text).length > TYPING_TEST_TEXT_MAX_FILE_BYTES) throw new Error(SAVE_ERRORS.TOO_LARGE)
  const saved = await window.vialAPI.typingTestTextStoreSave(name, text)
  if (!saved.success || !saved.data) {
    const reason = (saved.errorCode && SAVE_ERRORS[saved.errorCode]) ?? saved.error ?? 'unknown error'
    throw new Error(`the practice text could not be saved: ${reason}`)
  }
  clearFileImportTextCache(saved.data.id)
  emitTypingTestTextsChanged()
  const { id, name: savedName, wordCount } = saved.data
  return {
    saved: true,
    id,
    name: savedName,
    wordCount,
    ...(wordCount >= TYPING_TEST_TEXT_MAX_WORDS ? { note: `only the first ${TYPING_TEST_TEXT_MAX_WORDS} words were kept` } : {}),
  }
}

const FORMATS = ['vil', 'pdf', 'c'] as const
type Format = typeof FORMATS[number]

export async function exportKeymap(args: unknown, context: McpToolContext): Promise<unknown> {
  const { keyboard, actions } = requireWriter(context)
  const format = asArgs(args).format
  if (!FORMATS.includes(format as Format)) throw new Error('format must be vil, pdf or c')
  const { state } = keyboard
  // The editor's exports name the file after the device (useFileIO in App).
  const fileName = `${keyboard.deviceName}_current`
  let result: { success: boolean; filePath?: string; error?: string }
  if (format === 'vil') {
    result = await window.vialAPI.saveLayout(actions.serializeVialGui(), fileName)
  } else if (format === 'c') {
    result = await window.vialAPI.exportKeymapC(buildKeymapC(state), fileName)
  } else {
    const labels = state.definition?.layouts?.labels
    const options = labels ? decodeLayoutOptions(state.layoutOptions, labels) : new Map<number, number>()
    const macros = state.parsedMacros
      ?? (state.macroCount > 0 ? deserializeAllMacros(state.macroBuffer, state.vialProtocol, state.macroCount) : undefined)
    result = await window.vialAPI.exportPdf(buildKeymapPdf(state, keyboard.deviceName, options, macros), fileName)
  }
  if (result.success) return { saved: true, format, path: result.filePath ?? null }
  if (result.error === 'cancelled') return { saved: false, format, reason: 'cancelled' }
  throw new Error(`the export failed (${result.error ?? 'unknown error'})`)
}
