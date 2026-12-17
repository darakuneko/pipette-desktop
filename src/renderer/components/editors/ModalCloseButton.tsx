// SPDX-License-Identifier: GPL-2.0-or-later

import type { MouseEvent } from 'react'
import { useTranslation } from 'react-i18next'
import { X } from 'lucide-react'
import { ICON_LG } from '../../constants/ui-tokens'

interface Props {
  testid: string
  onClick: (e: MouseEvent<HTMLButtonElement>) => void
  /** Takes focus when the modal opens. */
  autoFocus?: boolean
}

export function ModalCloseButton({ testid, onClick, autoFocus }: Props) {
  const { t } = useTranslation()

  return (
    <button
      type="button"
      data-testid={testid}
      className="rounded p-1 text-content-muted hover:text-content"
      onClick={onClick}
      autoFocus={autoFocus}
      aria-label={t('common.close')}
    >
      <X size={ICON_LG} aria-hidden="true" />
    </button>
  )
}
