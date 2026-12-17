// SPDX-License-Identifier: GPL-2.0-or-later
//
// A settings card of the Settings / Import tab (`KeycodesOverlayPanel.tsx`):
// the label and an Edit button that takes the accent colours while the
// setting is on (the On / Off text is kept for screen readers only). The
// button keeps its size; a label too long for the card is cut off. Edit
// either opens the card's settings modal (`renderModal`; the card owns the
// modal's open state) or calls `onEdit` — exactly one of the two. Test ids
// are `${testId}-row`, `${testId}-status` and `${testId}-edit`. The strings
// are `common.on` / `common.off` / `common.edit`.

import { useCallback, useState, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { IMPORT_BTN } from './layout-store-types'
import { ROW_CLASS } from './modal-controls'

/** `IMPORT_BTN` (`layout-store-types.ts`) in the accent colours, like the
 *  status bar's active buttons (`StatusBar.tsx`). */
const EDIT_BTN_ON = 'rounded-lg border border-accent bg-accent/10 px-3 py-1.5 text-xs font-semibold text-accent hover:bg-accent/20'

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
      <span className="min-w-0 truncate text-sm font-medium text-content">{label}</span>
      <button
        type="button"
        className={`${on ? EDIT_BTN_ON : IMPORT_BTN} shrink-0`}
        onClick={() => (onEdit ? onEdit() : setOpen(true))}
        data-testid={`${testId}-edit`}
      >
        {t('common.edit')}
        <span className="sr-only" data-testid={`${testId}-status`}>
          {` (${on ? t('common.on') : t('common.off')})`}
        </span>
      </button>
      {renderModal?.(open, close)}
    </div>
  )
}
