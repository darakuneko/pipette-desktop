// SPDX-License-Identifier: GPL-2.0-or-later

import { useState, useEffect, useMemo, useRef } from 'react'
import { useTranslation } from 'react-i18next'
import type { KleKey } from '../../../shared/kle/types'
import { KeyboardWidget } from '../keyboard'
import { useEscapeSwallow } from '../../hooks/useEscapeClose'
import { computeUnlockKeyView } from './unlock-dialog-keys'

const UNLOCK_POLL_INTERVAL = 200 // ms
const MAX_CONSECUTIVE_ERRORS = 5 // treat as disconnect after this many consecutive poll errors
const EMPTY_KEYCODES = new Map<string, string>()

interface Props {
  keys: KleKey[]
  unlockKeys: [number, number][]
  layoutOptions?: Map<number, number>
  unlockStart: () => Promise<void>
  unlockPoll: () => Promise<number[]>
  onComplete: () => void
  onDisconnect?: () => void
  macroWarning?: boolean
}

export function UnlockDialog({
  keys,
  unlockKeys,
  layoutOptions,
  unlockStart,
  unlockPoll,
  onComplete,
  onDisconnect,
  macroWarning,
}: Props) {
  const { t } = useTranslation()
  const [counter, setCounter] = useState(0)
  const totalRef = useRef(0)
  const startedRef = useRef(false)
  const consecutiveErrorsRef = useRef(0)

  // Memoized because the poll re-renders this dialog every 200 ms and
  // KeyboardWidget (KeyboardWidget.tsx) is memo()'d on these props.
  const { highlightedKeys, missing, displayOptions } = useMemo(
    () => computeUnlockKeyView(keys, unlockKeys, layoutOptions),
    [keys, unlockKeys, layoutOptions],
  )

  // Store callbacks in refs so the interval handler always sees the
  // latest versions without re-triggering the useEffect.
  const unlockPollRef = useRef(unlockPoll)
  unlockPollRef.current = unlockPoll
  const onCompleteRef = useRef(onComplete)
  const onDisconnectRef = useRef(onDisconnect)
  onCompleteRef.current = onComplete
  onDisconnectRef.current = onDisconnect
  const busyRef = useRef(false)

  // Swallow Escape while the unlock dialog is mounted so parent modals
  // (KeymapEditor etc.) do not accidentally close on top of the unlock prompt.
  useEscapeSwallow()

  // Single useEffect: send unlockStart once, then poll via setInterval.
  // setInterval (like Python's QTimer) guarantees exactly one poll loop.
  useEffect(() => {
    let intervalId: ReturnType<typeof setInterval> | undefined
    let cancelled = false

    const pollOnce = async () => {
      if (cancelled || busyRef.current) return
      busyRef.current = true
      try {
        const data = await unlockPollRef.current()
        if (cancelled) return
        consecutiveErrorsRef.current = 0
        if (data.length < 3) return

        const unlocked = data[0]
        // Set until the firmware has left the sequence, during which it
        // ignores writes, also on a keyboard that reports itself unlocked.
        const inProgress = data[1]
        const cnt = data[2]

        if (cnt > totalRef.current) totalRef.current = cnt
        setCounter(cnt)

        if (unlocked === 1 && inProgress !== 1) {
          if (intervalId) clearInterval(intervalId)
          onCompleteRef.current()
          return
        }
      } catch {
        consecutiveErrorsRef.current++
        if (consecutiveErrorsRef.current >= MAX_CONSECUTIVE_ERRORS) {
          // Device likely disconnected — stop polling and notify parent
          if (intervalId) clearInterval(intervalId)
          onDisconnectRef.current?.()
          return
        }
      } finally {
        busyRef.current = false
      }
    }

    const start = async () => {
      if (startedRef.current) {
        intervalId = setInterval(() => void pollOnce(), UNLOCK_POLL_INTERVAL)
        return
      }
      startedRef.current = true
      try {
        await unlockStart()
        if (cancelled) return
        intervalId = setInterval(() => void pollOnce(), UNLOCK_POLL_INTERVAL)
      } catch {
        // Failed to start unlock — clean up via the parent's disconnect
        // handler so the dialog does not stay mounted with no poll loop
        // ever running (e.g. this leaves a boot-hidden launch stuck with
        // a hidden window otherwise).
        if (!cancelled) onDisconnectRef.current?.()
      }
    }

    start()

    return () => {
      cancelled = true
      if (intervalId) clearInterval(intervalId)
    }
  }, [unlockStart])

  // Derive progress from firmware counter
  const total = totalRef.current
  const progress = total > 0 ? total - counter : 0

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50">
      <div className="w-modal-md max-w-modal-vw rounded-lg bg-surface-alt p-6 shadow-xl">
        <h2 className="mb-4 text-lg font-semibold">{t('unlock.title')}</h2>
        <p className="mb-4 text-sm text-content-secondary">{t('unlock.instructions')}</p>

        <div className="mb-4 flex justify-center overflow-auto">
          <KeyboardWidget
            keys={keys}
            keycodes={EMPTY_KEYCODES}
            highlightedKeys={highlightedKeys}
            layoutOptions={displayOptions}
            readOnly
            scale={0.5}
          />
        </div>

        {/* Progress bar */}
        <div className="mb-2 flex items-center justify-between text-sm text-content-secondary">
          <span>{t('unlock.progress', { current: progress, total: total || '?' })}</span>
        </div>
        <div className="mb-4 h-2 overflow-hidden rounded bg-surface-dim">
          <div
            className="h-full bg-accent transition-all"
            style={{ width: total > 0 ? `${(progress / total) * 100}%` : '0%' }}
          />
        </div>

        <p className="text-xs text-content-muted">{t('unlock.hint')}</p>

        {missing.length > 0 && (
          <p role="status" className="mt-4 text-xs text-warning" data-testid="unlock-missing-keys">
            {t('unlock.missingKeys', {
              positions: missing.map(([row, col]) => `(${row}, ${col})`).join(', '),
            })}
          </p>
        )}

        {macroWarning && (
          <p className="mt-4 text-xs text-content-muted" data-testid="macro-unlock-warning">
            {t('editor.macro.unlockClickAgain')}
          </p>
        )}
      </div>
    </div>
  )
}
