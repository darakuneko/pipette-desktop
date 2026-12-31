// SPDX-License-Identifier: GPL-2.0-or-later

import { useState, useCallback, useEffect, useRef } from 'react'
import { useTranslation } from 'react-i18next'
import type { MacroAction } from '../../../shared/macro'
import { findByRecorderAlias, deserialize, type Keycode } from '../../../shared/keycodes/keycodes'

interface Props {
  onRecordComplete: (actions: MacroAction[]) => void
  onRecordingChange?: (recording: boolean) => void
  disabled?: boolean
}

const TAP_THRESHOLD_MS = 200

/** The `KeyboardEvent.key` names, in lower case, that are not the recorder
 *  alias of their keycode. */
const BROWSER_KEY_ALIASES: Record<string, string> = {
  ' ': 'space',
  arrowup: 'up',
  arrowdown: 'down',
  arrowleft: 'left',
  arrowright: 'right',
  control: 'ctrl',
  escape: 'esc',
  pageup: 'page up',
  pagedown: 'page down',
  capslock: 'caps lock',
  numlock: 'num lock',
  scrolllock: 'scroll lock',
  contextmenu: 'menu',
  meta: 'windows',
  super: 'windows',
}

/** The modifiers, which are held around the keys pressed while they are. */
const MODIFIERS = new Set([
  'KC_LCTRL', 'KC_RCTRL', 'KC_LSHIFT', 'KC_RSHIFT', 'KC_LALT', 'KC_RALT', 'KC_LGUI', 'KC_RGUI',
])

/** A key typed while one of the other modifiers is held is a key of a
 *  shortcut, not a character. */
const isShortcutModifier = (qmkId: string): boolean => MODIFIERS.has(qmkId) && !qmkId.endsWith('SHIFT')

interface Press {
  keycode: Keycode
  downAt: number
  /** Unset while the key is held. */
  upAt?: number
}

/** A key going down or up, in the order the browser reported it. */
interface Edge {
  press: Press
  up: boolean
}

/** The actions of the recorded edges, all of whose presses have ended. A key
 *  is written as down … up around later keys only when one is pressed while
 *  it is held and it is a modifier or has been held longer than a tap;
 *  otherwise the keys are written one after another in the order pressed,
 *  however they overlap. */
function recordedActions(edges: Edge[]): MacroAction[] {
  const held = new Set<Press>()
  const around = new Set<Press>()
  const rolledOver = new Set<Press>()
  for (const { press, up } of edges) {
    if (up) {
      held.delete(press)
      continue
    }
    for (const earlier of held) {
      rolledOver.add(earlier)
      if (MODIFIERS.has(earlier.keycode.qmkId) || press.downAt - earlier.downAt > TAP_THRESHOLD_MS) {
        around.add(earlier)
      }
    }
    held.add(press)
  }

  const actions: MacroAction[] = []
  let shortcutModifiers = 0
  for (const { press, up } of edges) {
    const { qmkId, printable } = press.keycode
    // MacroAction tap/down/up entries carry numeric keycodes in a `keycodes`
    // array (see src/shared/macro.ts) — the serializer and MacroActionItem
    // both iterate `action.keycodes`.
    const keycodes = (): number[] => [deserialize(qmkId)]
    if (around.has(press)) {
      actions.push({ type: up ? 'up' : 'down', keycodes: keycodes() })
      if (isShortcutModifier(qmkId)) shortcutModifiers += up ? -1 : 1
      continue
    }
    if (up) continue
    if (!rolledOver.has(press) && press.upAt! - press.downAt > TAP_THRESHOLD_MS) {
      actions.push({ type: 'down', keycodes: keycodes() }, { type: 'up', keycodes: keycodes() })
    } else if (shortcutModifiers === 0 && printable?.length === 1) {
      // Merge consecutive printable text characters
      const last = actions[actions.length - 1]
      if (last && last.type === 'text') last.text += printable
      else actions.push({ type: 'text', text: printable })
    } else {
      actions.push({ type: 'tap', keycodes: keycodes() })
    }
  }
  return actions
}

export function MacroRecorder({ onRecordComplete, onRecordingChange, disabled }: Props) {
  const { t } = useTranslation()
  const [recording, setRecording] = useState(false)

  useEffect(() => {
    onRecordingChange?.(recording)
  }, [recording, onRecordingChange])
  const edgesRef = useRef<Edge[]>([])
  /** The keys held now, by physical key. */
  const heldRef = useRef<Map<string, Press>>(new Map())

  const release = useCallback((id: string) => {
    const press = heldRef.current.get(id)
    if (!press) return
    heldRef.current.delete(id)
    press.upAt = Date.now()
    edgesRef.current.push({ press, up: true })
  }, [])

  /** Closes what is still held, the last pressed first. */
  const releaseAll = useCallback((only: (press: Press) => boolean = () => true) => {
    for (const [id, press] of [...heldRef.current].reverse()) if (only(press)) release(id)
  }, [release])

  useEffect(() => {
    if (!recording) return

    // By the physical key: its name can change while it is held (Shift+a is
    // "A" going down and "a" going up).
    const keyId = (e: KeyboardEvent): string => e.code || e.key.toLowerCase()

    const handleKeyDown = (e: KeyboardEvent) => {
      e.preventDefault()
      e.stopPropagation()
      const id = keyId(e)
      if (heldRef.current.has(id)) return // already tracking
      const name = e.key.toLowerCase()
      const keycode = findByRecorderAlias(BROWSER_KEY_ALIASES[name] ?? name)
      if (!keycode) return
      const press: Press = { keycode, downAt: Date.now() }
      heldRef.current.set(id, press)
      edgesRef.current.push({ press, up: false })
    }

    const handleKeyUp = (e: KeyboardEvent) => {
      e.preventDefault()
      e.stopPropagation()
      // macOS does not report the release of a key while Command is held.
      if (heldRef.current.get(keyId(e))?.keycode.qmkId === 'KC_LGUI') {
        releaseAll((press) => !MODIFIERS.has(press.keycode.qmkId))
      }
      release(keyId(e))
    }

    // Keys released in another window are not reported here.
    const handleBlur = () => releaseAll()

    document.addEventListener('keydown', handleKeyDown, true)
    document.addEventListener('keyup', handleKeyUp, true)
    window.addEventListener('blur', handleBlur)

    return () => {
      document.removeEventListener('keydown', handleKeyDown, true)
      document.removeEventListener('keyup', handleKeyUp, true)
      window.removeEventListener('blur', handleBlur)
    }
  }, [recording, release, releaseAll])

  const handleToggle = useCallback(() => {
    if (recording) {
      releaseAll()
      setRecording(false)
      onRecordComplete(recordedActions(edgesRef.current))
      edgesRef.current = []
    } else {
      edgesRef.current = []
      heldRef.current.clear()
      setRecording(true)
    }
  }, [recording, releaseAll, onRecordComplete])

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
