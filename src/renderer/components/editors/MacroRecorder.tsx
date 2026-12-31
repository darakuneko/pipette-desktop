// SPDX-License-Identifier: GPL-2.0-or-later

import { useState, useCallback, useEffect, useRef } from 'react'
import { useTranslation } from 'react-i18next'
import type { MacroAction } from '../../../shared/macro'
import { findByRecorderAlias, deserialize } from '../../../shared/keycodes/keycodes'

interface Props {
  onRecordComplete: (actions: MacroAction[]) => void
  onRecordingChange?: (recording: boolean) => void
  disabled?: boolean
}

const TAP_THRESHOLD_MS = 200

interface PendingKey {
  code: string
  downTime: number
}

export function MacroRecorder({ onRecordComplete, onRecordingChange, disabled }: Props) {
  const { t } = useTranslation()
  const [recording, setRecording] = useState(false)

  useEffect(() => {
    onRecordingChange?.(recording)
  }, [recording, onRecordingChange])
  const actionsRef = useRef<MacroAction[]>([])
  const pendingRef = useRef<Map<string, PendingKey>>(new Map())

  const flushPending = useCallback((code: string) => {
    const pending = pendingRef.current.get(code)
    if (!pending) return
    pendingRef.current.delete(code)

    const elapsed = Date.now() - pending.downTime
    const alias = pending.code.toLowerCase()
    const keycode = findByRecorderAlias(alias)

    if (elapsed <= TAP_THRESHOLD_MS) {
      // Short press = tap
      if (keycode?.printable && keycode.printable.length === 1) {
        // Merge consecutive printable text characters
        const last = actionsRef.current[actionsRef.current.length - 1]
        if (last && last.type === 'text') {
          last.text += keycode.printable
          return
        }
        actionsRef.current.push({ type: 'text', text: keycode.printable })
      } else if (keycode) {
        // MacroAction tap/down/up entries carry numeric keycodes in a
        // `keycodes` array (see src/shared/macro.ts) — the serializer and
        // MacroActionItem both iterate `action.keycodes`.
        actionsRef.current.push({ type: 'tap', keycodes: [deserialize(keycode.qmkId)] })
      }
    } else {
      // Long press = down + up
      if (keycode) {
        actionsRef.current.push({ type: 'down', keycodes: [deserialize(keycode.qmkId)] })
        actionsRef.current.push({ type: 'up', keycodes: [deserialize(keycode.qmkId)] })
      }
    }
  }, [])

  useEffect(() => {
    if (!recording) return

    const handleKeyDown = (e: KeyboardEvent) => {
      e.preventDefault()
      e.stopPropagation()
      const code = e.key
      if (pendingRef.current.has(code)) return // already tracking
      pendingRef.current.set(code, { code, downTime: Date.now() })
    }

    const handleKeyUp = (e: KeyboardEvent) => {
      e.preventDefault()
      e.stopPropagation()
      flushPending(e.key)
    }

    document.addEventListener('keydown', handleKeyDown, true)
    document.addEventListener('keyup', handleKeyUp, true)

    return () => {
      document.removeEventListener('keydown', handleKeyDown, true)
      document.removeEventListener('keyup', handleKeyUp, true)
    }
  }, [recording, flushPending])

  const handleToggle = useCallback(() => {
    if (recording) {
      // Flush any remaining pending keys
      for (const code of pendingRef.current.keys()) {
        flushPending(code)
      }
      setRecording(false)
      onRecordComplete(actionsRef.current)
      actionsRef.current = []
      pendingRef.current.clear()
    } else {
      actionsRef.current = []
      pendingRef.current.clear()
      setRecording(true)
    }
  }, [recording, flushPending, onRecordComplete])

  return (
    <button
      type="button"
      className={`rounded px-2.5 py-1 text-xs ${
        recording
          ? 'bg-danger text-content-inverse hover:bg-danger'
          : 'bg-surface-dim hover:bg-surface-raised disabled:opacity-50'
      }`}
      disabled={disabled}
      onClick={handleToggle}
    >
      {recording ? t('editor.macro.stopRecording') : t('editor.macro.record')}
    </button>
  )
}
