// SPDX-License-Identifier: GPL-2.0-or-later

import { useCallback, useEffect, useMemo, useState, type RefObject } from 'react'
import { KeyboardPane } from './KeyboardPane'
import { useLayerHoverPreview, type LayerHoverPreviewInput } from './use-layer-hover-preview'
import { useKeymapEntryHover } from './use-keymap-entry-hover'
import { useLayerSwitchFlash } from './use-layer-switch-flash'
import { registerLayerPanelHover } from './layer-panel-hover'
import { useEntryHoverPreviewEnabled } from '../keycodes/entry-hover-context'
import { EntryHoverBubble } from '../keycodes/EntryHoverBubble'
import { KeymapPackTabs, KeymapPackApplyButton, type KeymapPackTab } from './KeymapPackTabs'
import type { KleKey } from '../../../shared/kle/types'
import type { MacroAction } from '../../../shared/macro'
import type { TapDanceEntry } from '../../../shared/types/protocol'
import type { KeyFlashState } from '../keyboard/key-flash'
import type { KeyDragSwapHandlers } from '../keyboard/use-key-drag-swap'
import type { KeymapKeySwap } from './use-keymap-key-swap'

/** The two middle-click undo handlers, bundled so call sites thread a
 *  single field — see `KeyboardWidget`'s `onKeyAuxClick`/`onEncoderAuxClick`
 *  for what each one receives. */
export interface KeymapAuxUndoHandlers {
  onKeyAuxClick: (pos: { row: number; col: number }) => void
  onEncoderAuxClick: (pos: { idx: number; dir: number }) => void
}

/** Whether `pos` is the single currently selected key — the extra gate
 *  middle-click undo applies on top of the history-stack-top match
 *  `auxUndoHandlers` already does. Hovering an unselected key and
 *  middle-clicking it must never touch that key's history. */
function isSelectedKeyPos(selectedKey: { row: number; col: number } | null, pos: { row: number; col: number }): boolean {
  return selectedKey != null && selectedKey.row === pos.row && selectedKey.col === pos.col
}

/** Encoder analogue of `isSelectedKeyPos`. */
function isSelectedEncoderPos(selectedEncoder: { idx: number; dir: 0 | 1 } | null, pos: { idx: number; dir: number }): boolean {
  return selectedEncoder != null && selectedEncoder.idx === pos.idx && selectedEncoder.dir === pos.dir
}

export interface KeymapPrimaryPaneProps {
  showPackTabs: boolean
  packTab: KeymapPackTab
  keys: KleKey[]
  layerKeycodes: Map<string, string>
  layerEncoderKeycodes: Map<string, [string, string]>
  remappedKeys: Set<string>
  layerEncoderRemapped: Set<string>
  matrixMode: boolean
  pressedKeys: Set<string>
  everPressedKeys: Set<string>
  layoutOptions: Map<number, number>
  scale: number
  remapLabel?: (qmkId: string) => string
  /** `layerLabel(currentLayer)` computed once by the caller — the same
   *  value both branches below show. */
  currentLayerLabel: string
  /** Raw inputs for the simulation tab's own Apply button (`footerExtra`
   *  below) — built here, where its only consumer lives, rather than
   *  constructed unconditionally by the caller and discarded whenever
   *  this pane isn't even on the pack tab. */
  onRequestKeymapApply?: () => void
  keymapApplyBusy?: boolean
  keymapApplyError?: string | null
  contentRef?: RefObject<HTMLDivElement | null>
  primaryKeycodes: Map<string, string>
  primaryEncoderKeycodes: Map<string, [string, string]>
  selectedKey: { row: number; col: number } | null
  selectedEncoder: { idx: number; dir: 0 | 1 } | null
  selectedMaskPart: boolean
  selectedKeycode: string | null
  primaryRemappedKeys: Set<string>
  primaryRemappedEncoders: Set<string>
  flash?: KeyFlashState
  multiSelectedKeys: Set<string>
  primaryRemapLabel?: (qmkId: string) => string
  /** View Matrix wiring overlay — see `KeyboardWidget`'s `matrixWires`.
   *  Only reaches the normal/Base `KeyboardPane` branch below; the pack
   *  simulation preview branch never receives it. */
  matrixWires?: ReadonlyMap<string, { row: number; col: number }>
  /** Middle-click undo handlers. Reaches the normal/Base `KeyboardPane`
   *  branch only, never the pack simulation preview branch (which is
   *  `readOnly` and takes no selection props at all). Wrapped below with
   *  `isSelectedKeyPos`/`isSelectedEncoderPos` before being handed to
   *  `KeyboardPane` — middle-click only fires these for the currently
   *  selected key/encoder, never for a merely hovered one. */
  auxUndoHandlers?: KeymapAuxUndoHandlers
  handleKeyClick: (key: KleKey, maskClicked: boolean, event?: { ctrlKey: boolean; shiftKey: boolean }) => void
  handleKeyDoubleClick: (key: KleKey, rect: DOMRect, maskClicked: boolean) => void
  handleEncoderClick: (key: KleKey, dir: number, maskClicked: boolean) => void
  handleEncoderDoubleClick: (key: KleKey, dir: number, rect: DOMRect, maskClicked: boolean) => void
  handleDeselect: () => void
  handlePackTabChange: (tab: KeymapPackTab) => void
  keymapPackName?: string
  /** Inputs for the layer hover preview on the editable branch. Omitted
   *  means no hover handling at all — neither the preview nor the entry
   *  bubble, which shares these inputs. */
  layerHoverPreview?: LayerHoverPreviewInput
  /** Macros and Tap Dance entries for the entry hover bubble on the
   *  editable branch. Whether the bubble is on comes from
   *  `EntryHoverPreviewContext`. */
  hoverMacros?: MacroAction[][]
  hoverTapDance?: TapDanceEntry[]
  /** Drag to swap on the editable branch. Omitted turns it off. */
  keySwap?: KeymapKeySwap
}

/** `handler` with `cancel()` run first, kept referentially stable while
 *  both inputs are, so memoized key/encoder widgets don't re-render. */
function useCancelFirst<A extends unknown[]>(cancel: () => void, handler: (...args: A) => void): (...args: A) => void {
  return useCallback((...args: A) => {
    cancel()
    handler(...args)
  }, [cancel, handler])
}

const NO_LAYER_HOVER_PREVIEW: LayerHoverPreviewInput = {
  layers: 0, currentLayer: 0, keymap: new Map(), encoderLayout: new Map(), encoderCount: 0, layerLabel: String, blocked: true,
}

/** The dual `KeyboardPane` branches (simulation-tab preview vs. the real,
 *  fully editable pane — JIS/QWERTY/typing-test-adjacent states, and the
 *  Base tab reusing the exact same branch with swapped-in raw data) plus
 *  the vertical `KeymapPackTabs` strip attached flush to the pane's edge.
 *  Lives inside `KeymapEditor`'s `keymap-surface` container — only one of
 *  the two `<KeyboardPane>`s below ever renders at a time. */
export function KeymapPrimaryPane({
  showPackTabs, packTab, keys, layerKeycodes, layerEncoderKeycodes, remappedKeys, layerEncoderRemapped,
  matrixMode, pressedKeys, everPressedKeys, layoutOptions, scale, remapLabel, currentLayerLabel,
  onRequestKeymapApply, keymapApplyBusy, keymapApplyError, contentRef, primaryKeycodes, primaryEncoderKeycodes,
  selectedKey, selectedEncoder, selectedMaskPart, selectedKeycode,
  primaryRemappedKeys, primaryRemappedEncoders, flash, multiSelectedKeys,
  primaryRemapLabel, matrixWires, auxUndoHandlers,
  handleKeyClick, handleKeyDoubleClick, handleEncoderClick, handleEncoderDoubleClick,
  handleDeselect, handlePackTabChange, keymapPackName, layerHoverPreview, hoverMacros, hoverTapDance, keySwap,
}: KeymapPrimaryPaneProps): JSX.Element {
  const {
    layers, currentLayer, keymap, encoderLayout, encoderCount, isRemapped, layerLabel, deviceKey, blocked, enabled = true,
    timing, onLayerChange,
  } = layerHoverPreview ?? NO_LAYER_HOVER_PREVIEW
  const onBaseTab = showPackTabs && packTab === 'base'
  const surfaceKey = showPackTabs ? packTab : 'none'
  // No hover starts a preview or a bubble while a key is being dragged: a
  // preview would redraw the board under the drag, and its auto-switch
  // would change the layer the drop writes to. Turning `disabled` on also
  // drops a preview or bubble already showing.
  const [dragging, setDragging] = useState(false)
  // Modes both hover surfaces stay out of; each also has its own toggle.
  const hoverBlocked = blocked || dragging || multiSelectedKeys.size > 0 || (showPackTabs && packTab === 'pack')
  const preview = useLayerHoverPreview({
    layers, currentLayer, keymap, encoderLayout, encoderCount, isRemapped, deviceKey,
    remapLabel, timing, onLayerChange,
    raw: onBaseTab,
    disabled: hoverBlocked || !enabled,
    surfaceKey,
    realKeycodes: primaryKeycodes,
    realRemappedKeys: primaryRemappedKeys,
    realEncoderKeycodes: primaryEncoderKeycodes,
    realRemappedEncoders: primaryRemappedEncoders,
  })
  const entryHoverEnabled = useEntryHoverPreviewEnabled()
  const entryHover = useKeymapEntryHover({
    macros: hoverMacros, tapDance: hoverTapDance, enabled: entryHoverEnabled, disabled: hoverBlocked,
    currentLayer, keymap, encoderLayout, deviceKey, surfaceKey,
  })
  const { onKeyHover: layerKeyHover, onEncoderHover: layerEncoderHover, onLayerHover, onHoverEnd: layerHoverEnd } = preview
  // The layer panel's number buttons reach the preview through
  // `layer-panel-hover.ts`; `disabled` above gates them like key hovers.
  useEffect(
    () => registerLayerPanelHover({ onLayerHover, onHoverEnd: layerHoverEnd }),
    [onLayerHover, layerHoverEnd],
  )
  const { onKeyHover: entryKeyHover, onEncoderHover: entryEncoderHover, hide: entryHide } = entryHover
  const onKeyHover = useCallback((key: KleKey, keycode: string, rect: DOMRect) => {
    layerKeyHover(key)
    entryKeyHover(key, keycode, rect)
  }, [layerKeyHover, entryKeyHover])
  const onEncoderHover = useCallback((encoderIdx: number, dir: number, rect: DOMRect) => {
    layerEncoderHover(encoderIdx, dir)
    entryEncoderHover(encoderIdx, dir, rect)
  }, [layerEncoderHover, entryEncoderHover])
  const onHoverEnd = useCallback(() => {
    layerHoverEnd()
    entryHide()
  }, [layerHoverEnd, entryHide])
  const { previewLayer } = preview
  const previewing = previewLayer !== null
  const layerFlashKey = useLayerSwitchFlash(currentLayer, deviceKey, (showPackTabs && packTab === 'pack') || previewing)
  const previewLabel = previewLayer === null ? undefined : layerLabel(previewLayer)
  // Clicks always act on the real layer: drop the preview first so the
  // board shows what the click is about to edit.
  const { cancel } = preview
  const onKeyClick = useCancelFirst(cancel, handleKeyClick)
  const onKeyDoubleClick = useCancelFirst(cancel, handleKeyDoubleClick)
  const onEncoderClick = useCancelFirst(cancel, handleEncoderClick)
  const onEncoderDoubleClick = useCancelFirst(cancel, handleEncoderDoubleClick)
  // Middle-click only undoes the key/encoder the user has actually
  // selected — a stray middle click while merely hovering an unselected
  // key must never change it. `auxUndoHandlers` itself still does the
  // history-stack-top match; this gate runs first and simply drops the
  // call through when the clicked position isn't the current selection.
  const onKeyAuxClick = useCallback((pos: { row: number; col: number }) => {
    cancel()
    if (isSelectedKeyPos(selectedKey, pos)) auxUndoHandlers?.onKeyAuxClick(pos)
  }, [cancel, auxUndoHandlers, selectedKey])
  const onEncoderAuxClick = useCallback((pos: { idx: number; dir: number }) => {
    cancel()
    if (isSelectedEncoderPos(selectedEncoder, pos)) auxUndoHandlers?.onEncoderAuxClick(pos)
  }, [cancel, auxUndoHandlers, selectedEncoder])
  // A press drops the preview like a click does, so a drag starts from
  // (and drops onto) the real layer.
  const dragSwapHandlers = useMemo<KeyDragSwapHandlers | undefined>(() => keySwap && {
    onPress: () => {
      cancel()
      keySwap.onPress()
    },
    onDragStart: () => { setDragging(true) },
    onDragEnd: () => { setDragging(false) },
    onSwap: keySwap.onSwap,
  }, [keySwap, cancel])
  return (
    <div className="flex items-stretch">
      {showPackTabs && packTab === 'pack' ? (
        // Simulation pane: display data only — no selection props,
        // no click/double-click/deselect handlers at all. `readOnly`
        // (always `true` here, not a ternary) already makes
        // `KeyboardWidget` null out every handler it's given
        // regardless, and `KeyboardPane`'s own deselect-on-
        // background-click checks `!readOnly` too — omitting the
        // handlers here as well means read-only holds by
        // construction, not by three separate `packTab === 'pack'`
        // checks that could drift out of sync.
        <KeyboardPane
          paneId="primary" isActive={true}
          keys={keys} keycodes={layerKeycodes} encoderKeycodes={layerEncoderKeycodes}
          selectedKey={null} selectedEncoder={null} selectedMaskPart={false} selectedKeycode={null}
          pressedKeys={matrixMode ? pressedKeys : undefined} everPressedKeys={matrixMode ? everPressedKeys : undefined}
          remappedKeys={remappedKeys} remappedEncoders={layerEncoderRemapped}
          layoutOptions={layoutOptions} scale={scale}
          remapLabel={remapLabel}
          layerLabel={currentLayerLabel} layerLabelTestId="layer-label"
          preview
          footerExtra={
            <KeymapPackApplyButton
              onRequestKeymapApply={onRequestKeymapApply}
              keymapApplyBusy={keymapApplyBusy}
              keymapApplyError={keymapApplyError}
            />
          }
          readOnly
          contentRef={contentRef}
        />
      ) : (
        // Also the "no tabs" pane (JIS/QWERTY/typing-test-adjacent
        // states) — the `showPackTabs && packTab === 'base'`
        // case reuses this exact block rather than a second copy,
        // swapping only the keycode/remap source variables below
        // (`primaryKeycodes` etc.) for the Base tab's raw data.
        <KeyboardPane
          paneId="primary" isActive={true} keys={keys}
          keycodes={previewing ? preview.keycodes : primaryKeycodes} encoderKeycodes={previewing ? preview.encoderKeycodes : primaryEncoderKeycodes}
          selectedKey={selectedKey} selectedEncoder={selectedEncoder} selectedMaskPart={selectedMaskPart} selectedKeycode={selectedKeycode}
          pressedKeys={matrixMode ? pressedKeys : undefined} everPressedKeys={matrixMode ? everPressedKeys : undefined}
          remappedKeys={previewing ? preview.remappedKeys : primaryRemappedKeys}
          remappedEncoders={previewing ? preview.remappedEncoders : primaryRemappedEncoders}
          // A flash marks positions on the real layer, so it would light
          // unrelated keys of the previewed one.
          flash={previewing ? undefined : flash}
          multiSelectedKeys={multiSelectedKeys}
          layoutOptions={layoutOptions} scale={scale}
          remapLabel={primaryRemapLabel}
          matrixWires={matrixWires}
          onKeyAuxClick={auxUndoHandlers ? onKeyAuxClick : undefined} onEncoderAuxClick={auxUndoHandlers ? onEncoderAuxClick : undefined}
          keySwap={dragSwapHandlers}
          layerLabel={previewLabel ?? currentLayerLabel} layerLabelTestId="layer-label"
          preview={previewing} layerFlashKey={layerFlashKey}
          onKeyClick={onKeyClick}
          onKeyDoubleClick={onKeyDoubleClick}
          onEncoderClick={onEncoderClick}
          onEncoderDoubleClick={onEncoderDoubleClick}
          onKeyHover={layerHoverPreview ? onKeyHover : undefined}
          onKeyHoverEnd={layerHoverPreview ? onHoverEnd : undefined}
          hoverOuterPartOnly={!!layerHoverPreview}
          onEncoderHover={layerHoverPreview ? onEncoderHover : undefined}
          onEncoderHoverEnd={layerHoverPreview ? onHoverEnd : undefined}
          onDeselect={handleDeselect} contentRef={contentRef}
        />
      )}
      {showPackTabs && (
        <KeymapPackTabs activeTab={packTab} onTabChange={handlePackTabChange} packName={keymapPackName ?? ''} />
      )}
      <EntryHoverBubble bubble={entryHover.bubble} />
    </div>
  )
}
