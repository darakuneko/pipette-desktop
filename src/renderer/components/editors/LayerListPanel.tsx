// SPDX-License-Identifier: GPL-2.0-or-later

import { useEffect } from 'react'
import { useTranslation } from 'react-i18next'
import { ChevronsLeft, ChevronsRight } from 'lucide-react'
import { ICON_SM } from '../../constants/ui-tokens'
import { useInlineRename } from '../../hooks/useInlineRename'
import { PANEL_COLLAPSED_WIDTH } from './keymap-editor-types'
import { Tooltip } from '../ui/Tooltip'

const LAYER_NUM_BASE = 'w-8 shrink-0 rounded-md border flex items-center justify-center py-1.5 cursor-pointer text-xs font-semibold tabular-nums transition-colors'
const LAYER_NAME_BASE = 'flex-1 min-w-0 rounded-md border px-3 py-1.5 transition-colors'

function layerNumClass(active: boolean): string {
  if (active) return `${LAYER_NUM_BASE} border-accent bg-accent text-content-inverse`
  return `${LAYER_NUM_BASE} border-edge bg-surface/20 text-content-muted hover:bg-surface-dim`
}

function layerNameClass(active: boolean, editable: boolean): string {
  const base = editable ? `${LAYER_NAME_BASE} cursor-pointer` : LAYER_NAME_BASE
  if (active) return `${base} border-accent/50 bg-accent/5`
  return `${base} border-edge bg-surface/20 hover:border-content-muted/30`
}

const LAYER_TOGGLE_BTN = 'flex items-center justify-center rounded-md p-0.5 text-content-muted hover:text-content hover:bg-surface-dim transition-colors'

export interface LayerListPanelProps {
  layers: number
  currentLayer: number
  onLayerChange: (layer: number) => void
  layerNames?: string[]
  onSetLayerName?: (layer: number, name: string) => void
  collapsed?: boolean
  onToggleCollapse?: () => void
  /** Pointer entered layer `layer`'s number button. */
  onLayerHover?: (layer: number) => void
  /** Pointer left the list or entered a name box, a rename started, or
   *  the panel unmounted. Gaps between number buttons keep the hover. */
  onLayerHoverEnd?: () => void
}

function LayerNumButton({ index, active, onLayerChange, onHover }: {
  index: number
  active: boolean
  onLayerChange: (layer: number) => void
  onHover: (layer: number) => void
}) {
  return (
    <div
      className={layerNumClass(active)}
      data-testid={`layer-panel-layer-num-${index}`}
      onClick={() => onLayerChange(index)}
      onMouseEnter={() => onHover(index)}
    >
      {index}
    </div>
  )
}

export function LayerListPanel({
  layers, currentLayer, onLayerChange, layerNames, onSetLayerName, collapsed, onToggleCollapse, onLayerHover, onLayerHoverEnd,
}: LayerListPanelProps) {
  const { t } = useTranslation()
  // Layer names fall back to a computed "Layer N" label when empty, so
  // clearing the field is a valid rename (unlike stored layouts/packs/
  // favorites, which require a non-empty name).
  const layerRename = useInlineRename<number>({ allowEmpty: true })
  const renaming = !collapsed && layerRename.editingId !== null

  // An unmount sends no mouseleave, so end the hover here.
  useEffect(() => () => onLayerHoverEnd?.(), [onLayerHoverEnd])

  function handleNumHover(layerIndex: number): void {
    if (!renaming) onLayerHover?.(layerIndex)
  }

  function startLayerRename(layerIndex: number, name: string): void {
    onLayerHoverEnd?.()
    layerRename.startRename(layerIndex, name)
  }

  function commitLayerRename(layerIndex: number): void {
    const trimmed = layerRename.commitRename(layerIndex)
    if (trimmed !== null) {
      const changed = trimmed !== (layerNames?.[layerIndex] ?? '')
      if (changed && onSetLayerName) {
        onSetLayerName(layerIndex, trimmed)
      }
    }
  }

  function handleLayerRenameKeyDown(e: React.KeyboardEvent<HTMLInputElement>, layerIndex: number): void {
    if (e.key === 'Enter') {
      commitLayerRename(layerIndex)
    } else if (e.key === 'Escape') {
      e.stopPropagation()
      layerRename.cancelRename()
    }
  }

  // Outer container clips content and transitions width.
  // Inner content is always full-width (w-44); collapsing just shrinks the
  // visible area so names slide out horizontally.
  return (
    <div
      className="shrink-0 overflow-hidden rounded-xl border border-edge bg-picker-bg transition-width duration-200 ease-out"
      style={{ width: collapsed ? PANEL_COLLAPSED_WIDTH : '11rem' }}
      data-testid={collapsed ? 'layer-list-panel-collapsed' : 'layer-list-panel'}
    >
      <div className="flex h-full w-44 flex-col p-2">
        <div className="min-h-0 flex-1 overflow-y-auto">
          <div className="flex flex-col gap-1 pb-1" onMouseLeave={onLayerHoverEnd}>
            {Array.from({ length: layers }, (_, i) => {
              const name = layerNames?.[i] ?? ''
              const defaultLabel = t('editor.keymap.layerN', { n: i })
              const isActive = i === currentLayer
              const isEditing = !collapsed && layerRename.editingId === i

              return (
                <div
                  key={i}
                  className="flex shrink-0 items-center gap-1.5"
                  data-testid={`layer-panel-layer-${i}`}
                >
                  <LayerNumButton index={i} active={isActive} onLayerChange={onLayerChange} onHover={handleNumHover} />
                  <div
                    className={`${collapsed ? 'hidden' : layerNameClass(isActive, !!onSetLayerName)}${layerRename.confirmedId === i ? ' confirm-flash' : ''}`}
                    data-testid={`layer-panel-layer-name-box-${i}`}
                    onMouseEnter={onLayerHoverEnd}
                    onClick={!collapsed && onSetLayerName ? () => { if (!isEditing) startLayerRename(i, name) } : undefined}
                  >
                    {isEditing && onSetLayerName ? (
                      <input
                        data-testid={`layer-panel-layer-name-input-${i}`}
                        className="w-full border-b border-edge bg-transparent text-xs text-content focus:outline-none focus:border-accent"
                        value={layerRename.editLabel}
                        onChange={(e) => layerRename.setEditLabel(e.target.value)}
                        placeholder={defaultLabel}
                        autoFocus
                        maxLength={32}
                        onBlur={() => commitLayerRename(i)}
                        onKeyDown={(e) => handleLayerRenameKeyDown(e, i)}
                      />
                    ) : (
                      <span
                        className={`block truncate text-xs ${isActive ? 'text-content' : 'text-content-secondary'}`}
                        data-testid={`layer-panel-layer-name-${i}`}
                      >
                        {name || defaultLabel}
                      </span>
                    )}
                  </div>
                </div>
              )
            })}
          </div>
        </div>
        <div className="shrink-0">
          <div className="border-t border-edge" style={collapsed ? { maxWidth: '2rem' } : undefined} />
          <div className="flex pt-2">
            <Tooltip content={collapsed ? t('editor.keymap.expandLayers') : t('editor.keymap.collapseLayers')}>
              <button
                type="button"
                className={LAYER_TOGGLE_BTN}
                onClick={onToggleCollapse}
                aria-label={collapsed ? t('editor.keymap.expandLayers') : t('editor.keymap.collapseLayers')}
                data-testid={collapsed ? 'layer-panel-expand-btn' : 'layer-panel-collapse-btn'}
              >
                {collapsed ? <ChevronsRight size={ICON_SM} aria-hidden="true" /> : <ChevronsLeft size={ICON_SM} aria-hidden="true" />}
              </button>
            </Tooltip>
          </div>
        </div>
      </div>
    </div>
  )
}
