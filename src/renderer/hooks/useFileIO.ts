// SPDX-License-Identifier: GPL-2.0-or-later

import { useCallback, useState } from 'react'
import { useTranslation } from 'react-i18next'
import type { VilFile } from '../../shared/types/protocol'
import { hasValidKeycodes, isVilFile } from '../../shared/vil-file'
import { isVialGuiFile, vialGuiToVil } from '../../shared/vil-compat'
import { withHexKeycodesOf, withoutInvalidMacroText } from '../../shared/vial-gui-dialect'
import { isKnownVialProtocol } from '../../shared/keycodes/convert-keycode'
import { serializeMacro, jsonToMacroActions, macroKeycodesFit } from '../../shared/macro'
import { applyVilErrorKey, type ApplyVilResult } from './keyboard-types'

export interface UseFileIOOptions {
  deviceUid: string
  deviceName: string
  /** The Vial protocol of the keyboard on screen. */
  vialProtocol?: number
  serialize: () => VilFile
  serializeVialGui?: () => string
  applyVilFile: (vil: VilFile) => Promise<ApplyVilResult>
  keymapCGenerator?: () => string
  pdfGenerator?: () => string
}

export function useFileIO({
  deviceUid,
  deviceName,
  vialProtocol: keyboardProtocol,
  serialize,
  serializeVialGui,
  applyVilFile,
  keymapCGenerator,
  pdfGenerator,
}: UseFileIOOptions) {
  const { t } = useTranslation()
  const [error, setError] = useState<string | null>(null)
  const [saving, setSaving] = useState(false)
  const [loading, setLoading] = useState(false)

  // Shared wrapper for export operations that follow the same
  // generate-content -> call-IPC -> handle-result pattern
  async function runExport(
    generate: () => string,
    send: (content: string, name: string) => Promise<{ success: boolean; error?: string }>,
    errorKey: string,
  ): Promise<boolean> {
    setError(null)
    setSaving(true)
    try {
      const content = generate()
      const result = await send(content, deviceName)
      if (!result.success) {
        if (result.error !== 'cancelled') {
          setError(t(errorKey))
        }
        return false
      }
      return true
    } catch {
      setError(t(errorKey))
      return false
    } finally {
      setSaving(false)
    }
  }

  const saveLayout = useCallback(
    () => runExport(
      () => serializeVialGui ? serializeVialGui() : JSON.stringify(serialize(), null, 2),
      window.vialAPI.saveLayout,
      'error.saveFailed',
    ),
    [serialize, serializeVialGui, deviceName, t],
  )

  const loadLayout = useCallback(async (): Promise<boolean> => {
    setError(null)
    setLoading(true)
    try {
      const result = await window.vialAPI.loadLayout(t('fileIO.loadLayout'))
      if (!result.success) {
        if (result.error !== 'cancelled') {
          setError(t('error.loadFailed'))
        }
        return false
      }

      const rawJson = result.data!
      const parsed: unknown = JSON.parse(rawJson)

      let vil: VilFile
      let macrosWithInvalidText: number[] = []
      if (isVilFile(parsed)) {
        // Pipette native format
        vil = parsed
      } else if (isVialGuiFile(parsed)) {
        // vial-gui format: convert macros and build VilFile
        const fileData = parsed as Record<string, unknown>
        // Its keycodes, names or hex, are read as the keycodes of the keyboard
        // on screen, so the file made of them is one of that keyboard's protocol.
        const vialProtocol = isKnownVialProtocol(keyboardProtocol) ? keyboardProtocol : (fileData.vial_protocol as number) ?? 6
        const data = withHexKeycodesOf(fileData, vialProtocol)
        const { macros: macroJsonArrays, changed } = withoutInvalidMacroText((data.macro as unknown[][]) ?? [])
        macrosWithInvalidText = changed
        const macroBuffer = convertVialGuiMacros(macroJsonArrays, vialProtocol)
        if (!macroBuffer) {
          setError(t('error.loadFailed'))
          return false
        }
        vil = vialGuiToVil(data, rawJson, macroBuffer)
        vil.macroJson = macroJsonArrays
        vil.vialProtocol = vialProtocol
      } else {
        setError(t('error.loadFailed'))
        return false
      }

      if (!hasValidKeycodes(vil)) {
        setError(t('error.loadFailed'))
        return false
      }

      // UID mismatch check — compare as BigInt to ignore hex case/padding differences
      if (deviceUid !== '0x0' && BigInt(vil.uid) !== BigInt(deviceUid)) {
        const confirmed = window.confirm(t('fileIO.uidMismatchConfirm'))
        if (!confirmed) {
          return false
        }
      }

      if (macrosWithInvalidText.length > 0) {
        const macros = macrosWithInvalidText.map((index) => `M${index}`).join(', ')
        if (!window.confirm(t('fileIO.macroTextConfirm', { macros }))) return false
      }

      const r = await applyVilFile(vil)
      if (!r.ok) {
        setError(t(applyVilErrorKey(r)))
        return false
      }
      return true
    } catch {
      setError(t('error.loadFailed'))
      return false
    } finally {
      setLoading(false)
    }
  }, [deviceUid, keyboardProtocol, applyVilFile, t])

  const exportKeymapC = useCallback((): Promise<boolean> => {
    if (!keymapCGenerator) return Promise.resolve(false)
    return runExport(keymapCGenerator, window.vialAPI.exportKeymapC, 'error.exportKeymapCFailed')
  }, [keymapCGenerator, deviceName, t])

  const exportPdf = useCallback((): Promise<boolean> => {
    if (!pdfGenerator) return Promise.resolve(false)
    return runExport(pdfGenerator, window.vialAPI.exportPdf, 'error.exportPdfFailed')
  }, [pdfGenerator, deviceName, t])

  const clearError = useCallback(() => setError(null), [])

  return { saveLayout, loadLayout, exportKeymapC, exportPdf, error, saving, loading, clearError }
}

/** The macro buffer of vial-gui macros, or null when a macro has a keycode
 *  it cannot hold. A macro that cannot be parsed is left empty. */
function convertVialGuiMacros(macroJsonArrays: unknown[][], vialProtocol: number): number[] | null {
  const buffer: number[] = []
  for (const macroJson of macroJsonArrays) {
    const json = JSON.stringify(macroJson)
    const actions = jsonToMacroActions(json)
    if (actions) {
      if (!macroKeycodesFit(actions, vialProtocol)) return null
      buffer.push(...serializeMacro(actions, vialProtocol))
    }
    buffer.push(0) // NUL terminator
  }
  return buffer
}
