// SPDX-License-Identifier: GPL-2.0-or-later

import { useRef } from 'react'
import type { RefObject } from 'react'
import { createPortal } from 'react-dom'
import { TabbedKeycodes } from '../keycodes/TabbedKeycodes'
import { KeycodesOverlayPanel } from './KeycodesOverlayPanel'
import { LayerListPanel } from './LayerListPanel'
import { hoverLayerPanel, endLayerPanelHover } from './layer-panel-hover'
import { useAnchoredPosition } from '../ui/AnchoredPopover'
import type { KeymapEditorProps } from './keymap-editor-types'
import type { Keycode } from '../../../shared/keycodes/keycodes'
import type { parseLayoutLabels } from '../../../shared/layout-options'
import type { TabContentOverride } from '../keycodes/tabbed-keycodes-model'

/** `KeymapEditorProps` covers every plain pass-through field below
 *  (layers/currentLayer/onLayerChange/layerNames/onSetLayerName for
 *  `LayerListPanel`; basicViewType/splitKeyMode/quickSelect/autoAdvance/
 *  unlocked/isDummy/toolsExtra/dataPanel/keyEditorZoom/onExportLayoutPdf*
 *  for `KeycodesOverlayPanel`; pickerRemapLabel for both); these additions
 *  are values `KeymapEditor` only has at render time from its own hooks
 *  (selection state, the layout-options panel, View Matrix mode, the
 *  layer/tab footer builders, ...). */
export interface KeymapPickerRegionProps extends KeymapEditorProps {
  layerPanelCollapsed: boolean
  toggleLayerPanel: () => void
  layoutPickerContent: React.ReactNode
  onKeyboardTabVisibleChange: (visible: boolean) => void
  packTabReadOnly: boolean
  gatedHandleKeycodeSelect: (kc: Keycode) => void
  handlePickerMultiSelect: (
    index: number,
    keycode: number,
    event: { ctrlKey: boolean; shiftKey: boolean },
    tabKeycodeNumbers: number[],
  ) => void
  pickerSelectedIndices: Set<number>
  selectedKey: { row: number; col: number } | null
  selectedEncoder: { idx: number; dir: 0 | 1 } | null
  handleDeselect: () => void
  clearPickerSelection: () => void
  configuredKeycodes?: Set<string>
  isMaskKey: boolean
  isLMMask: boolean
  tabFooterContent: Record<string, React.ReactNode>
  tabContentOverride: TabContentOverride | undefined
  layoutPanelOpen: boolean
  layoutPanelRef: RefObject<HTMLDivElement | null>
  layoutButtonRef: RefObject<HTMLButtonElement | null>
  viewMatrixActive: boolean
  onToggleViewMatrixMode: () => void
  matrixMode: boolean
  hasMatrixTester: boolean
  handleMatrixToggle: () => void
  hasLayoutOptions: boolean
  parsedLayoutOptions: ReturnType<typeof parseLayoutLabels>
  layoutValues: Map<number, number>
  handleLayoutOptionChange: (index: number, value: number) => Promise<void>
  /** Overrides `KeymapEditorProps.autoAdvance` (optional there) —
   *  `KeymapEditor` always passes its own already-defaulted local, same
   *  reasoning as `KeymapTypingTestPane`'s `scale` override. */
  autoAdvance: boolean
}

/** The entire keycode picker area — layer list, tabs/tiles, and the overlay
 *  settings panel (incl. its View Matrix card; it opens below its button in
 *  the editor's top-right corner, `keymap-editor-toolbar.tsx`, its right
 *  and bottom edges on the palette's) — rendered
 *  as a SIBLING of `keymap-surface`, never inside it (the picker's "actual"
 *  tint must never inherit the simulation tab's `remap-simulated` CSS
 *  override). Hidden entirely by the caller while View Matrix mode is
 *  active or typing-test mode is on — this component doesn't gate on
 *  either itself. */
export function KeymapPickerRegion(props: KeymapPickerRegionProps): JSX.Element {
  const {
    layers, currentLayer, onLayerChange, layerNames, onSetLayerName, layerPanelCollapsed, toggleLayerPanel,
    layoutPickerContent, onKeyboardTabVisibleChange, packTabReadOnly, gatedHandleKeycodeSelect, handlePickerMultiSelect,
    pickerSelectedIndices, selectedKey, selectedEncoder, handleDeselect, clearPickerSelection,
    configuredKeycodes, isMaskKey, isLMMask, tabFooterContent, tabContentOverride,
    basicViewType, onBasicViewTypeChange, splitKeyMode, onSplitKeyModeChange, pickerRemapLabel,
    layoutPanelOpen, layoutPanelRef, layoutButtonRef,
    hasLayoutOptions, parsedLayoutOptions, layoutValues, handleLayoutOptionChange,
    autoAdvance, onAutoAdvanceChange, viewMatrixActive, onToggleViewMatrixMode,
    viewMatrixWires, layerPreviewSettings,
    entryHoverPreview, onEntryHoverPreviewChange,
    quickSelect, onQuickSelectChange, matrixMode, hasMatrixTester, handleMatrixToggle,
    unlocked, onLock, onUnlock, onTypingRecordDisarm, unlockStatusKnown, typingRecordEnabled, isDummy, toolsExtra, dataPanel, keyEditorZoom, onKeyEditorZoomChange,
    onExportLayoutPdfAll, onExportLayoutPdfCurrent,
  } = props
  // `TabbedKeycodes` is this row's last item and stretches to its height,
  // so the row's right and bottom edges are the palette's.
  const regionRef = useRef<HTMLDivElement>(null)
  const panelPosition = useAnchoredPosition(layoutButtonRef, layoutPanelOpen, { boundRef: regionRef })

  return (
    <div ref={regionRef} data-testid="keymap-picker-region" className="flex min-h-0 flex-1 gap-2">
      {onLayerChange && layers > 1 && (
        <LayerListPanel layers={layers} currentLayer={currentLayer} onLayerChange={onLayerChange}
          layerNames={layerNames} onSetLayerName={onSetLayerName} collapsed={layerPanelCollapsed} onToggleCollapse={toggleLayerPanel}
          onLayerHover={hoverLayerPanel} onLayerHoverEnd={endLayerPanelHover} />
      )}
      <TabbedKeycodes
        keyboardPickerContent={layoutPickerContent}
        onKeyboardTabVisibleChange={onKeyboardTabVisibleChange}
        // Simulation tab is completely read-only: no picker click can
        // paste into the shared selection state, and no picker
        // multi-select can accumulate a selection that would still be
        // sitting there — pasteable — once the user switches back to Base.
        onKeycodeSelect={packTabReadOnly ? undefined : gatedHandleKeycodeSelect}
        onKeycodeMultiSelect={packTabReadOnly ? undefined : handlePickerMultiSelect}
        pickerSelectedIndices={pickerSelectedIndices}
        pickerMultiSelectEnabled={!packTabReadOnly && !selectedKey && !selectedEncoder}
        onBackgroundClick={handleDeselect}
        onTabChange={() => { clearPickerSelection() }}
        highlightedKeycodes={configuredKeycodes} maskOnly={isMaskKey} lmMode={isLMMask} showHint={!isMaskKey}
        tabFooterContent={tabFooterContent} tabContentOverride={tabContentOverride}
        basicViewType={basicViewType} onBasicViewTypeChange={onBasicViewTypeChange} splitKeyMode={splitKeyMode} remapLabel={pickerRemapLabel}
        tabReorder
      />
      {/* At the document root so it can sit under its button, which is
          outside this region. Stays mounted while closed (invisible, inert)
          so its tab and inputs survive reopening. Its React events bubble
          to this region's root, not through `TabbedKeycodes`, whose
          background click deselects the selected key. The click-outside
          and Escape close is `useLayoutOptionsPanel.ts`. Its right and
          bottom edges line up with the palette's; its tabs scroll inside. */}
      {createPortal(
        <div id="keycodes-overlay-panel" ref={layoutPanelRef}
          className={`fixed z-40 w-fit min-w-keycode-panel max-w-keycode-panel overflow-hidden rounded-lg border border-edge bg-surface-alt shadow-xl ${layoutPanelOpen ? '' : 'invisible'}`}
          style={{ top: panelPosition.top, right: panelPosition.right, bottom: panelPosition.bottom }}
          inert={!layoutPanelOpen || undefined}
        >
          <KeycodesOverlayPanel
            hasLayoutOptions={hasLayoutOptions} layoutOptions={parsedLayoutOptions} layoutValues={layoutValues}
            onLayoutOptionChange={handleLayoutOptionChange} autoAdvance={autoAdvance} onAutoAdvanceChange={onAutoAdvanceChange}
            onToggleViewMatrixMode={onToggleViewMatrixMode} viewMatrixWires={viewMatrixWires}
            layerPreviewSettings={layerPreviewSettings}
            entryHoverPreview={entryHoverPreview !== false} onEntryHoverPreviewChange={onEntryHoverPreviewChange}
            splitKeyMode={splitKeyMode} onSplitKeyModeChange={onSplitKeyModeChange}
            quickSelect={quickSelect} onQuickSelectChange={onQuickSelectChange}
            matrixMode={matrixMode} hasMatrixTester={hasMatrixTester} onToggleMatrix={viewMatrixActive ? undefined : handleMatrixToggle}
            unlocked={unlocked ?? false} onLock={onLock} onUnlock={onUnlock}
            onTypingRecordDisarm={onTypingRecordDisarm} unlockStatusKnown={unlockStatusKnown}
            typingRecordEnabled={typingRecordEnabled} isDummy={isDummy}
            toolsExtra={toolsExtra} dataPanel={dataPanel}
            keyEditorZoom={keyEditorZoom} onKeyEditorZoomChange={onKeyEditorZoomChange}
            onExportLayoutPdfAll={onExportLayoutPdfAll} onExportLayoutPdfCurrent={onExportLayoutPdfCurrent}
          />
        </div>,
        document.body,
      )}
    </div>
  )
}
