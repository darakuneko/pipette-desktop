// SPDX-License-Identifier: GPL-2.0-or-later

import { useCallback, useMemo, useState } from 'react'
import { useTranslation } from 'react-i18next'
// Second consumer of the settings-modal 2-step confirm (fully prop-driven,
// so the domain name is the only oddity). If a third consumer appears,
// extract it to a generically named shared component instead.
import { DisconnectConfirmButton } from '../settings-modal/DisconnectConfirmButton'
import { UpwardSelect, type UpwardSelectOption } from '../UpwardSelect'
import { BTN_ACCENT_OUTLINE_XS } from '../../constants/ui-tokens'
import { IMPORT_BTN } from './layout-store-types'

const LABEL_CLASS = 'text-xs text-content-secondary'

type ViewMatrixAxis = 'row' | 'col'

interface AxisSelectProps {
  label: string
  axis: ViewMatrixAxis
  /** Effective value of the single selected key — ignored (blank
   *  placeholder shown) unless `showValue` is true. */
  value: number
  /** Number of options: `0 .. optionCount - 1`. View positions are logical,
   *  not physical, so both axes share the same range — see `matrixRows` /
   *  `matrixCols` on `ViewMatrixPanelProps` for why. */
  optionCount: number
  disabled: boolean
  showValue: boolean
  blankLabel: string
  onChange: (axis: ViewMatrixAxis, value: number) => void
}

/** One Row/Col dropdown — the two axes render identically apart from the
 *  label, value, option range, and which axis the change reports. The list
 *  opens upward: the row sits at the bottom of the modal, where a native
 *  `<select>` list (WebKitGTK) opens downward past the window's edge. */
function AxisSelect({ label, axis, value, optionCount, disabled, showValue, blankLabel, onChange }: AxisSelectProps) {
  const options = useMemo<UpwardSelectOption[]>(
    () => Array.from({ length: optionCount }, (_, i) => ({ id: String(i), name: String(i) })),
    [optionCount],
  )
  const handleChange = useCallback((v: string) => onChange(axis, Number(v)), [onChange, axis])
  return (
    <div className={`flex items-center gap-2 ${LABEL_CLASS}`}>
      <span>{label}</span>
      <UpwardSelect
        value={showValue ? String(value) : ''}
        triggerName={showValue ? undefined : blankLabel}
        onChange={handleChange}
        options={options}
        aria-label={label}
        disabled={disabled}
        testId={`view-matrix-${axis}-select`}
      />
    </div>
  )
}

export interface ViewMatrixPanelProps {
  /** Clears every saved position override (after the 2-step confirm). */
  onReset: () => void
  /** The wiring overlay (`PipetteSettings.viewMatrixWires`, `pipette-settings.ts`);
   *  the keymap shows the change at once, the modal's and the editor's. */
  wires: boolean
  onWiresChange: (next: boolean) => void
  /** Number of keys currently selected for editing (0, 1, or many). */
  selectionCount: number
  /** Effective (override ?? physical) position of the single selected key.
   *  Only meaningful when `selectionCount === 1` — with 0 or 2+ keys
   *  selected, the selects fall back to a blank placeholder instead. */
  effectiveRow: number
  effectiveCol: number
  /** Row/Col select option ranges (`0 .. count - 1`). Both are set to the
   *  same value by the caller — the larger of the keyboard definition's
   *  physical matrix dimensions — because view positions are logical
   *  ordering, not a physical grid readout. Direct-pin keyboards declare
   *  degenerate 1×N or N×1 matrices, so capping each axis to its own
   *  physical dimension would collapse one axis to a single option and
   *  make 2D view ordering impossible. */
  matrixRows: number
  matrixCols: number
  /** Saves the picked value on one axis for the whole selection —
   *  immediately, there is no separate Save step. */
  onAxisChange: (axis: ViewMatrixAxis, value: number) => void
}

/**
 * The View Matrix modal's footer row (`ViewMatrixModal.tsx`): the View
 * Wires button (pressed while the overlay is on), Row/Col selects that edit
 * the current selection's view position immediately (no Save step), and —
 * at the right end, apart from the everyday controls — a 2-step confirm
 * that clears the saved position overrides and falls back to the physical
 * Vial matrix. Every change is
 * saved as it is made, so the row has no Done; the modal closes with its ×
 * or Escape. Keys whose effective view position collides with another
 * key's are flagged on the modal's keymap via a shared fill colour (see
 * `useViewMatrixEditing.ts`) instead of a separate warning here.
 */
export function ViewMatrixPanel({
  onReset, wires, onWiresChange, selectionCount, effectiveRow, effectiveCol,
  matrixRows, matrixCols, onAxisChange,
}: ViewMatrixPanelProps) {
  const { t } = useTranslation()
  const [confirming, setConfirming] = useState(false)

  const hasSelection = selectionCount > 0
  // A single selected key shows its own value; 0 or 2+ selected keys show
  // the blank placeholder (2+ may not share the same effective position).
  const showValue = selectionCount === 1
  const blankLabel = t('editor.viewMatrix.blankOption')

  return (
    <div className="flex flex-wrap items-center gap-4" data-testid="view-matrix-panel">
      <button
        type="button"
        aria-pressed={wires}
        className={wires ? BTN_ACCENT_OUTLINE_XS : IMPORT_BTN}
        onClick={() => onWiresChange(!wires)}
        data-testid="view-matrix-wires-toggle"
      >
        {t('editor.viewMatrix.wires')}
      </button>
      <AxisSelect
        label={t('editor.viewMatrix.rowLabel')} axis="row" value={effectiveRow} optionCount={matrixRows}
        disabled={!hasSelection} showValue={showValue} blankLabel={blankLabel} onChange={onAxisChange}
      />
      <AxisSelect
        label={t('editor.viewMatrix.colLabel')} axis="col" value={effectiveCol} optionCount={matrixCols}
        disabled={!hasSelection} showValue={showValue} blankLabel={blankLabel} onChange={onAxisChange}
      />
      <div className="ml-auto">
        <DisconnectConfirmButton
          confirming={confirming}
          onRequestConfirm={() => setConfirming(true)}
          onCancelConfirm={() => setConfirming(false)}
          onConfirm={() => { setConfirming(false); onReset() }}
          disconnectLabelKey="common.reset"
          confirmLabelKey="common.confirmReset"
          disconnectTestId="view-matrix-reset-button"
          confirmTestId="view-matrix-reset-confirm-button"
          cancelTestId="view-matrix-reset-cancel-button"
        />
      </div>
    </div>
  )
}
