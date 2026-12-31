// SPDX-License-Identifier: GPL-2.0-or-later

// The View Matrix modal's editing state (`ViewMatrixModal.tsx`, mounted
// only while the modal is open, so its clicks re-render only the modal):
// per-key click selection, the footer's Row/Col axis edits, and the R/C
// legend / collision colour / wiring overlay drawn on the modal's keymap.

import { useCallback, useMemo } from 'react'
import { posKey } from '../../../shared/kle/pos-key'
import type { KleKey } from '../../../shared/kle/types'
import type { ViewMatrixCell } from '../../../shared/types/pipette-settings'
import { KEY_DUPLICATE_COLOR } from '../keyboard/constants'
import { applyViewMatrixAxisToSelection, buildEffectiveCells, effectiveViewPos } from './view-matrix'
import { useViewMatrixSelection } from './useViewMatrixSelection'
import type { ViewMatrixPanelProps } from './ViewMatrixPanel'

export interface UseViewMatrixEditingOptions {
  /** Every key of the layout, layout-option alternates included. */
  keys: KleKey[]
  /** The visible, selectable keys — the Shift-range order. */
  selectableKeys: KleKey[]
  viewMatrix?: Record<string, ViewMatrixCell>
  onViewMatrixChange?: (next: Record<string, ViewMatrixCell> | undefined, reset?: boolean) => void
  /** Persisted wiring-overlay toggle (`PipetteSettings.viewMatrixWires` in
   *  `pipette-settings.ts`); the modal's footer switches it. */
  viewMatrixWires?: boolean
  onViewMatrixWiresChange?: (next: boolean) => void
  rows?: number
  cols?: number
}

export interface UseViewMatrixEditingReturn {
  /** Physical "row,col" of the keys selected for the footer's selects. */
  selectedKeys: Set<string>
  /** Each key's legend replaced by its effective "R n / C n". */
  labelOverrides: Map<string, { outer: string; inner: string; masked: boolean }>
  /** The fill of keys whose effective position collides with another's;
   *  undefined when none collide. */
  keyColors?: Map<string, string>
  /** The wiring overlay, while View Wires is on. */
  matrixWires?: ReadonlyMap<string, ViewMatrixCell>
  onKeyClick: (key: KleKey, maskClicked: boolean, event?: { ctrlKey: boolean; shiftKey: boolean }) => void
  onDeselect: () => void
  panel: ViewMatrixPanelProps
}

export function useViewMatrixEditing({
  keys, selectableKeys, viewMatrix, onViewMatrixChange, viewMatrixWires, onViewMatrixWiresChange, rows, cols,
}: UseViewMatrixEditingOptions): UseViewMatrixEditingReturn {
  const { selectedKeys, selectKey, toggleKeySelection, extendSelection, clearSelection } = useViewMatrixSelection()

  // Clicking a key selects it for the footer's Row/Col selects — encoders
  // and decals have no physical row/col to override, so they stay
  // unaffected. Ctrl/Cmd toggles the key in/out of a multi-selection,
  // Shift extends a contiguous range (the normal keymap multi-select's
  // modifier conventions — see `useKeymapMultiSelect.ts`).
  const onKeyClick = useCallback((
    key: KleKey,
    _maskClicked: boolean,
    event?: { ctrlKey: boolean; shiftKey: boolean },
  ) => {
    // Hidden layout-option alternates never reach this handler —
    // KeyboardWidget only wires rendered keys.
    if (key.decal || key.encoderIdx >= 0) return
    if (event?.ctrlKey) { toggleKeySelection(key.row, key.col); return }
    // Declaration-order on purpose — ranging by the view order being edited
    // would shift the range domain mid-edit.
    if (event?.shiftKey) { extendSelection(key.row, key.col, selectableKeys); return }
    selectKey(key.row, key.col)
  }, [toggleKeySelection, extendSelection, selectKey, selectableKeys])

  // Physical positions of the selected keys, parsed from the "row,col"
  // string set into the shape `applyViewMatrixAxisToSelection`
  // (`view-matrix.ts`) expects.
  const selectedPositions = useMemo(() => [...selectedKeys].map((pos) => {
    const [row, col] = pos.split(',').map(Number)
    return { row, col }
  }), [selectedKeys])

  // Effective position of the single selected key — null with 0 or 2+ keys
  // selected, where the panel's selects show a blank placeholder instead
  // since a multi-selection's members may not share the same position.
  const effectiveSingle = useMemo(() => {
    if (selectedPositions.length !== 1) return null
    const { row, col } = selectedPositions[0]
    return effectiveViewPos(viewMatrix, row, col)
  }, [selectedPositions, viewMatrix])

  // Row/Col select handler — a single selected key writes just that key's
  // override; 2+ selected keys bulk-apply the axis across the whole
  // selection in one `onViewMatrixChange` write, each key keeping its own
  // value on the other axis (see `applyViewMatrixAxisToSelection` in
  // `view-matrix.ts`).
  const onAxisChange = useCallback((axis: 'row' | 'col', value: number) => {
    if (selectedPositions.length === 0) return
    onViewMatrixChange?.(applyViewMatrixAxisToSelection(viewMatrix, selectedPositions, axis, value))
  }, [selectedPositions, viewMatrix, onViewMatrixChange])

  // View positions are logical, not physical — they only need to sort keys
  // into a 2D grid, not mirror the firmware's electrical matrix. Direct-pin
  // keyboards declare degenerate physical matrices (1×N or N×1, one row/col
  // per GPIO pin with no real electrical grid), so capping each select to
  // its own physical dimension would collapse one axis to a single option
  // and make 2D view ordering impossible. Both selects therefore share the
  // same option count: the larger of the two physical dimensions.
  const axisOptionCount = Math.max(rows ?? 0, cols ?? 0)

  const effectiveCells = useMemo(() => buildEffectiveCells(keys, viewMatrix), [keys, viewMatrix])

  // One pass over `effectiveCells` builds the per-key R/C label override
  // and the fill colour map that flags keys whose effective position
  // collides with another key's (the Auto Move order between colliding
  // keys is ambiguous until resolved).
  const { labelOverrides, keyColors } = useMemo(() => {
    const overrides = new Map<string, { outer: string; inner: string; masked: boolean }>()
    // Effective position -> physical "row,col" keys resolving to it, used
    // below to find every key involved in a collision (group size > 1).
    const groups = new Map<string, string[]>()
    for (const [physPos, effective] of effectiveCells) {
      overrides.set(physPos, { outer: `R ${effective.row}\nC ${effective.col}`, inner: '', masked: false })
      const effPos = posKey(effective.row, effective.col)
      const group = groups.get(effPos)
      if (group) group.push(physPos)
      else groups.set(effPos, [physPos])
    }
    const duplicateKeyColors = new Map<string, string>()
    for (const group of groups.values()) {
      if (group.length <= 1) continue
      for (const physPos of group) duplicateKeyColors.set(physPos, KEY_DUPLICATE_COLOR)
    }
    return { labelOverrides: overrides, keyColors: duplicateKeyColors.size > 0 ? duplicateKeyColors : undefined }
  }, [effectiveCells])

  return {
    selectedKeys,
    labelOverrides,
    keyColors,
    matrixWires: viewMatrixWires ? effectiveCells : undefined,
    onKeyClick,
    onDeselect: clearSelection,
    panel: {
      onReset: () => onViewMatrixChange?.(undefined, true),
      wires: !!viewMatrixWires,
      onWiresChange: (next) => onViewMatrixWiresChange?.(next),
      selectionCount: selectedPositions.length,
      effectiveRow: effectiveSingle?.row ?? 0,
      effectiveCol: effectiveSingle?.col ?? 0,
      matrixRows: axisOptionCount,
      matrixCols: axisOptionCount,
      onAxisChange,
    },
  }
}
