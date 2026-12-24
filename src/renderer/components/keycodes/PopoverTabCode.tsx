// SPDX-License-Identifier: GPL-2.0-or-later

import { useState, useCallback, useEffect } from 'react'
import { useTranslation } from 'react-i18next'
import { serialize, isLMKeycode, resolve } from '../../../shared/keycodes/keycodes'
import { BTN_PRIMARY } from '../../constants/ui-tokens'

interface Props {
  currentKeycode: number
  maskOnly?: boolean
  onRawKeycodeSelect: (code: number) => void
  isRawCodeAllowed?: (code: number) => boolean
}

function parseHexDigits(input: string, maxDigits: number): number | null {
  const trimmed = input.trim()
  if (!trimmed) return null
  if (trimmed.length > maxDigits) return null
  if (!/^[0-9a-fA-F]+$/.test(trimmed)) return null
  return parseInt(trimmed, 16)
}

function extractDisplayCode(code: number, lmMode: boolean, maskOnly: boolean): number {
  if (lmMode) return code & resolve('QMK_LM_MASK')
  if (maskOnly) return code & 0x00ff
  return code
}

function mergeInnerCode(currentCode: number, inner: number, lmMode: boolean, maskOnly: boolean): number {
  if (lmMode) {
    const lmMask = resolve('QMK_LM_MASK')
    return (currentCode & ~lmMask) | (inner & lmMask)
  }
  if (maskOnly) return (currentCode & 0xff00) | (inner & 0x00ff)
  return inner
}

function formatHex(code: number, digits: number): string {
  return code.toString(16).padStart(digits, '0').toUpperCase()
}

export function PopoverTabCode({ currentKeycode, maskOnly, onRawKeycodeSelect, isRawCodeAllowed }: Props) {
  const { t } = useTranslation()
  const [hexInput, setHexInput] = useState('')
  const lmMode = maskOnly && isLMKeycode(currentKeycode)
  const maxDigits = maskOnly ? 2 : 4

  useEffect(() => {
    const displayCode = extractDisplayCode(currentKeycode, !!lmMode, !!maskOnly)
    setHexInput(formatHex(displayCode, maxDigits))
  }, [currentKeycode, maskOnly, lmMode, maxDigits])

  const maxCode = extractDisplayCode(0xffff, !!lmMode, !!maskOnly)
  const parsed = parseHexDigits(hexInput, maxDigits)
  const fullCode = parsed !== null && parsed <= maxCode
    ? mergeInnerCode(currentKeycode, parsed, !!lmMode, !!maskOnly)
    : null
  const range = `0x${formatHex(0, maxDigits)}–0x${formatHex(maxCode, maxDigits)}`
  const qmkLabel = fullCode !== null ? serialize(fullCode) : null
  const isRefused = fullCode !== null && isRawCodeAllowed?.(fullCode) === false
  // `serialize` falls back to hex for a value no keycode names.
  const isUnnamed = qmkLabel !== null && qmkLabel.startsWith('0x')
  const isChanged = fullCode !== null && fullCode !== currentKeycode
  const canApply = isChanged && !isRefused
  const showUnnamedNote = isUnnamed && isChanged

  const handleApply = useCallback(() => {
    if (canApply && fullCode !== null) {
      onRawKeycodeSelect(fullCode)
    }
  }, [canApply, fullCode, onRawKeycodeSelect])

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'Enter' && canApply) {
      handleApply()
    }
  }

  return (
    <div className="flex flex-col gap-3">
      <div>
        <div className="mb-1 text-xs text-content-secondary">
          {t('editor.keymap.keyPopover.hexLabel', { range })}
        </div>
        <div className="flex items-center gap-1">
          <span className="text-sm font-mono text-content-muted">0x</span>
          <input
            type="text"
            value={hexInput}
            onChange={(e) => setHexInput(e.target.value)}
            onKeyDown={handleKeyDown}
            placeholder={maskOnly ? '00' : '0000'}
            maxLength={maxDigits}
            className="w-full rounded border border-edge bg-surface px-2.5 py-1.5 text-sm font-mono uppercase focus:border-accent focus:outline-none"
            data-testid="popover-hex-input"
          />
        </div>
      </div>

      {qmkLabel !== null && !isUnnamed && (
        <div className="text-xs text-content-secondary">
          {t('editor.keymap.keyPopover.qmkLabel', { value: qmkLabel })}
        </div>
      )}

      {(isRefused || showUnnamedNote) && (
        <div className={`text-xs ${isRefused ? 'text-danger' : 'text-warning'}`} role="status">
          {isRefused
            ? t('editor.keymap.keyPopover.macroCodeUnsupported')
            : t('editor.keymap.keyPopover.unnamedCode')}
        </div>
      )}

      <button
        type="button"
        className={`self-end ${BTN_PRIMARY}`}
        disabled={!canApply}
        onClick={handleApply}
        data-testid="popover-code-apply"
      >
        {t('common.apply')}
      </button>
    </div>
  )
}
