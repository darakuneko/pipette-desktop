// SPDX-License-Identifier: GPL-2.0-or-later
//
// The Auto Layer Preview card of the Settings / Import tab: the label, the
// on/off state, and the Edit button that opens `LayerPreviewSettingsModal`
// (`LayerPreviewSettingsModal.tsx`).

import { useCallback, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { IMPORT_BTN } from './layout-store-types'
import { ROW_CLASS } from './modal-controls'
import { LayerPreviewSettingsModal, type LayerPreviewSettings } from './LayerPreviewSettingsModal'

interface Props {
  settings: LayerPreviewSettings
}

export function LayerPreviewSettingsCard({ settings }: Props): JSX.Element {
  const { t } = useTranslation()
  const [open, setOpen] = useState(false)
  const close = useCallback(() => setOpen(false), [])

  const { enabled } = settings
  return (
    <div className={`${ROW_CLASS} min-w-0`} data-testid="overlay-layer-hover-preview-row">
      <div className="flex min-w-0 flex-wrap items-center gap-1.5">
        <span className="min-w-0 text-sm font-medium text-content">{t('editorSettings.layerHoverPreview')}</span>
        <span
          className={`text-xs ${enabled ? 'text-accent' : 'text-content-muted'}`}
          data-testid="overlay-layer-hover-preview-status"
        >
          {enabled ? t('editorSettings.layerPreview.on') : t('editorSettings.layerPreview.off')}
        </span>
      </div>
      <button
        type="button"
        className={`${IMPORT_BTN} shrink-0`}
        onClick={() => setOpen(true)}
        data-testid="overlay-layer-hover-preview-edit"
      >
        {t('editorSettings.layerPreview.edit')}
      </button>
      <LayerPreviewSettingsModal open={open} onClose={close} settings={settings} />
    </div>
  )
}
