// SPDX-License-Identifier: GPL-2.0-or-later
//
// Settings of the layer hover preview (Auto Layer Preview), opened from the
// Settings / Import tab's Edit button: on/off, the dwell before a preview
// shows, and switching to the previewed layer once its preview has stayed
// on for a set time. Values are per keyboard (`PipetteSettings`,
// `pipette-settings.ts`).

import { useEffect, useState } from 'react'
import { createPortal } from 'react-dom'
import { useTranslation } from 'react-i18next'
import { useEscapeClose } from '../../hooks/useEscapeClose'
import { ModalCloseButton } from './ModalCloseButton'
import { ROW_CLASS, SettingsToggleRow } from './modal-controls'
import { MODAL_SM } from './store-modal-shared'
import type { LayerHoverTiming } from './use-layer-hover-preview'
import {
  LAYER_HOVER_PREVIEW_DELAY_MS, LAYER_HOVER_AUTO_SWITCH_MS, clampMs, type MsRange,
} from '../../../shared/types/pipette-settings'

export interface LayerPreviewSettings extends LayerHoverTiming {
  enabled: boolean
  onEnabledChange: (enabled: boolean) => void
  onDelayMsChange: (ms: number) => void
  onAutoSwitchChange: (enabled: boolean) => void
  onAutoSwitchMsChange: (ms: number) => void
}

// The Key Editor Zoom input of the Settings / Import tab (`KeycodesOverlayPanel.tsx`).
const MS_INPUT_CLASS = 'zoom-factor-input w-16 rounded border border-edge bg-surface pl-2 pr-1 py-0.5 text-xs text-content text-right focus:border-accent focus:outline-none disabled:opacity-50 disabled:cursor-not-allowed'
const MS_STEP = 50

/** A whole-ms number, saved only on blur or Enter: clamped into `range`,
 *  and an empty or non-numeric entry goes back to the saved value. */
function MsRow({ label, value, range, disabled, onChange, testId }: {
  label: string
  value: number
  range: MsRange
  disabled: boolean
  onChange: (ms: number) => void
  testId: string
}): JSX.Element {
  const { t } = useTranslation()
  const [text, setText] = useState(String(value))
  useEffect(() => {
    setText(String(value))
  }, [value])
  const commit = (): void => {
    const n = Number(text)
    const next = text.trim() === '' || Number.isNaN(n) ? value : clampMs(n, range)
    setText(String(next))
    if (next !== value) onChange(next)
  }
  return (
    <div className={ROW_CLASS} data-testid={`${testId}-row`}>
      <span className="min-w-0 flex-1 text-sm font-medium text-content">{label}</span>
      <div className="flex items-center gap-1.5">
        <input
          type="number"
          min={range.min}
          max={range.max}
          step={MS_STEP}
          value={text}
          disabled={disabled}
          onChange={(e) => setText(e.target.value)}
          onBlur={commit}
          onKeyDown={(e) => e.key === 'Enter' && commit()}
          className={MS_INPUT_CLASS}
          aria-label={label}
          data-testid={`${testId}-input`}
        />
        <span className="text-xs text-content-muted">{t('editorSettings.layerPreview.ms')}</span>
      </div>
    </div>
  )
}

interface Props {
  open: boolean
  onClose: () => void
  settings: LayerPreviewSettings
}

export function LayerPreviewSettingsModal({ open, onClose, settings }: Props): JSX.Element | null {
  const { t } = useTranslation()
  useEscapeClose(onClose, open)

  if (!open) return null
  const { enabled, delayMs, autoSwitch, autoSwitchMs } = settings
  const title = t('editorSettings.layerHoverPreview')

  // Portaled to document.body: the host panel (`KeymapPickerRegion.tsx`)
  // has a transform, which would become the containing block of a fixed
  // overlay, and turns `inert` while closed. React still bubbles the
  // portal's clicks to the panel's ancestors, whose background click
  // deselects the key (`TabbedKeycodes.tsx`), so none leave the backdrop.
  return createPortal(
    <div
      className="fixed inset-0 z-60 flex items-center justify-center bg-black/50"
      data-testid="layer-preview-settings-backdrop"
      onClick={(e) => {
        e.stopPropagation()
        onClose()
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="layer-preview-settings-title"
        className={`${MODAL_SM} rounded-2xl border border-edge bg-surface-alt shadow-xl`}
        onClick={(e) => e.stopPropagation()}
        data-testid="layer-preview-settings-modal"
      >
        <div className="flex items-center justify-between border-b border-edge px-5 pt-4 pb-3">
          <h2 id="layer-preview-settings-title" className="text-lg font-bold text-content">{title}</h2>
          <ModalCloseButton testid="layer-preview-settings-close" onClick={onClose} />
        </div>
        <div className="flex flex-col gap-2 px-5 py-4">
          <SettingsToggleRow
            rowTestId="layer-preview-enabled-row" toggleTestId="layer-preview-enabled-toggle"
            label={t('editorSettings.layerPreview.enabled')} labelTone="content"
            on={enabled} onToggle={() => settings.onEnabledChange(!enabled)}
          />
          <MsRow
            label={t('editorSettings.layerPreview.delay')} value={delayMs}
            range={LAYER_HOVER_PREVIEW_DELAY_MS}
            disabled={!enabled} onChange={settings.onDelayMsChange}
            testId="layer-preview-delay"
          />
          <SettingsToggleRow
            rowTestId="layer-preview-auto-switch-row" toggleTestId="layer-preview-auto-switch-toggle"
            label={t('editorSettings.layerPreview.autoSwitch')} description={t('editorSettings.layerPreview.autoSwitchHint')}
            labelTone="content" on={autoSwitch} disabled={!enabled}
            onToggle={() => settings.onAutoSwitchChange(!autoSwitch)}
          />
          <MsRow
            label={t('editorSettings.layerPreview.autoSwitchDelay')} value={autoSwitchMs}
            range={LAYER_HOVER_AUTO_SWITCH_MS}
            disabled={!enabled || !autoSwitch} onChange={settings.onAutoSwitchMsChange}
            testId="layer-preview-auto-switch-delay"
          />
        </div>
      </div>
    </div>,
    document.body,
  )
}
