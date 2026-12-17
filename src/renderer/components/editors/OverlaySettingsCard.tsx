// SPDX-License-Identifier: GPL-2.0-or-later
//
// A settings card of the Settings / Import tab (`KeycodesOverlayPanel.tsx`):
// the label, the On / Off state, and an Edit button. Edit either opens the
// card's settings modal (`renderModal`; the card owns the modal's open
// state) or calls `onEdit` — exactly one of the two. Test ids are
// `${testId}-row`, `${testId}-status` and `${testId}-edit`. The strings are
// `common.on` / `common.off` / `common.edit`.

import { useCallback, useState, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { IMPORT_BTN } from './layout-store-types'
import { ROW_CLASS } from './modal-controls'

type EditAction =
  | { renderModal: (open: boolean, onClose: () => void) => ReactNode; onEdit?: never }
  | { onEdit: () => void; renderModal?: never }

type Props = {
  label: string
  on: boolean
  testId: string
} & EditAction

export function OverlaySettingsCard({ label, on, testId, renderModal, onEdit }: Props): JSX.Element {
  const { t } = useTranslation()
  const [open, setOpen] = useState(false)
  const close = useCallback(() => setOpen(false), [])

  return (
    <div className={`${ROW_CLASS} min-w-0`} data-testid={`${testId}-row`}>
      <div className="flex min-w-0 flex-wrap items-center gap-1.5">
        <span className="min-w-0 text-sm font-medium text-content">{label}</span>
        <span className={`text-xs ${on ? 'text-accent' : 'text-content-muted'}`} data-testid={`${testId}-status`}>
          {on ? t('common.on') : t('common.off')}
        </span>
      </div>
      <button
        type="button"
        className={`${IMPORT_BTN} shrink-0`}
        onClick={() => (onEdit ? onEdit() : setOpen(true))}
        data-testid={`${testId}-edit`}
      >
        {t('common.edit')}
      </button>
      {renderModal?.(open, close)}
    </div>
  )
}
