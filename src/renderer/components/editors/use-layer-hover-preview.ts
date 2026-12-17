// SPDX-License-Identifier: GPL-2.0-or-later
//
// Layer hover preview: dwelling on a layer key (MO / LT / TG / ... — anything
// `getLayerOpTarget` (`keycodes-classify.ts`) recognizes) on a key or an
// encoder direction, or on a layer number in the layer panel, redraws the
// whole keyboard with the target layer's contents without touching
// `currentLayer`, the selection or the undo history. A key or encoder
// preview ends as soon as the pointer leaves it; a panel preview ends when
// the panel calls `onHoverEnd`. With auto-switch on, a preview that stays
// on for the set time switches `currentLayer` to it, as a click on the
// layer panel would.

import { useCallback, useEffect, useLayoutEffect, useMemo, useRef } from 'react'
import { serialize } from '../../../shared/keycodes/keycodes'
import { getLayerOpTarget } from '../../../shared/keycodes/keycodes-classify'
import type { KleKey } from '../../../shared/kle/types'
import { encoderPosKey, posKey } from '../../../shared/kle/pos-key'
import { useSharedHoverBubble } from '../../hooks/use-shared-hover-bubble'
import { useLatestRef } from '../../hooks/use-latest-ref'
import { useHideOnChange } from '../../hooks/use-hide-on-change'
import { EMPTY_REMAPPED } from './keymap-editor-types'
import { useLayerKeycodes } from './use-layer-keycodes'

/** The Auto Layer Preview timing, as the keyboard's settings hold it. */
export interface LayerHoverTiming {
  /** Dwell before a preview shows. */
  delayMs: number
  /** Switch to the previewed layer once its preview has stayed on for
   *  `autoSwitchMs`. */
  autoSwitch: boolean
  autoSwitchMs: number
}

/** What `KeymapEditor` hands `KeymapPrimaryPane` for the preview. */
export interface LayerHoverPreviewInput {
  layers: number
  currentLayer: number
  keymap: Map<string, number>
  encoderLayout: Map<string, number>
  encoderCount: number
  isRemapped?: (qmkId: string) => boolean
  /** Footer label for a layer, e.g. "Layer 2" or the user's layer name. */
  layerLabel: (layer: number) => string
  /** Changes when the connected keyboard changes. */
  deviceKey?: string
  /** True while the Key Popover is open or the picker holds paste
   *  targets. `KeymapPrimaryPane` hides the entry hover bubble while it
   *  is true as well. */
  blocked: boolean
  /** The Auto Layer Preview toggle. Omitted means on. */
  enabled?: boolean
  /** Omitted (an editor without the keyboard's settings) means
   *  `SHARED_BUBBLE_OPEN_DELAY_MS` (`use-shared-hover-bubble.ts`) and no
   *  auto-switch. */
  timing?: LayerHoverTiming
  /** What a click on the layer panel calls; auto-switch calls it too. */
  onLayerChange?: (layer: number) => void
}

export interface UseLayerHoverPreviewOptions extends Omit<LayerHoverPreviewInput, 'blocked' | 'enabled' | 'layerLabel'> {
  remapLabel?: (qmkId: string) => string
  /** Build raw (never remapped) maps, matching the Base tab's own data. */
  raw: boolean
  /** Any mode the preview must stay out of. */
  disabled: boolean
  /** Identifies the visible pack tab; a change cancels the preview. */
  surfaceKey: string
  /** The real layer's keycodes / remap tint as currently displayed. The
   *  hovered key or encoder direction keeps these during a preview so its
   *  inner (tap) rect stays clickable and moving onto it can still cancel
   *  the preview. */
  realKeycodes: Map<string, string>
  realRemappedKeys: Set<string>
  realEncoderKeycodes: Map<string, [string, string]>
  realRemappedEncoders: Set<string>
}

export interface UseLayerHoverPreviewReturn {
  /** The layer being shown instead of `currentLayer`, or null. */
  previewLayer: number | null
  keycodes: Map<string, string>
  encoderKeycodes: Map<string, [string, string]>
  remappedKeys: Set<string>
  remappedEncoders: Set<string>
  onKeyHover: (key: KleKey) => void
  onEncoderHover: (encoderIdx: number, dir: number) => void
  /** Previews `layer` itself, for the layer panel's number buttons. The
   *  first one waits for the dwell; once a panel preview has shown, the
   *  next numbers switch right away until `onHoverEnd`, a key or encoder
   *  hover, or a change that drops the preview. */
  onLayerHover: (layer: number) => void
  /** Ends a key, encoder or panel hover. */
  onHoverEnd: () => void
  /** Drops a pending or visible preview. */
  cancel: () => void
}

/** Where a preview started. Kept as a union because a key's `posKey` and
 *  an encoder direction's `encoderPosKey` can be the same string. */
export type LayerHoverSource =
  | { kind: 'key'; row: number; col: number }
  | { kind: 'encoder'; idx: number; dir: number }
  | { kind: 'panel'; layer: number }

/** The inputs a preview was started under. A preview is only shown while
 *  every field still matches, so an edit, a layer switch or a device
 *  change never renders a stale frame even before the clearing effect
 *  below has run. */
interface PreviewTarget {
  layer: number
  source: LayerHoverSource
  currentLayer: number
  keymap: Map<string, number>
  encoderLayout: Map<string, number>
  deviceKey?: string
  surfaceKey: string
}

/** The inputs a preview is checked against. */
interface PreviewInputs {
  currentLayer: number
  keymap: Map<string, number>
  encoderLayout: Map<string, number>
  deviceKey?: string
  surfaceKey: string
  disabled: boolean
}

/** True while `target` was started under the same inputs as `s`. */
function isStartedUnder(target: PreviewTarget, s: PreviewInputs): boolean {
  return !s.disabled
    && target.currentLayer === s.currentLayer
    && target.keymap === s.keymap
    && target.encoderLayout === s.encoderLayout
    && target.deviceKey === s.deviceKey
    && target.surfaceKey === s.surfaceKey
}

/** Target layer of a raw keycode read on `currentLayer`. Null for a
 *  missing value, non-layer keycodes, the current layer itself and layers
 *  the keyboard doesn't have. */
function layerOfCode(code: number | undefined, currentLayer: number, layers: number): number | null {
  if (code === undefined) return null
  const target = getLayerOpTarget(serialize(code))
  if (!target) return null
  return previewableLayer(target.layer, currentLayer, layers)
}

/** Target layer of `source` on `currentLayer`, or null. */
function resolveSourceLayer(
  source: LayerHoverSource,
  s: { keymap: Map<string, number>; encoderLayout: Map<string, number>; currentLayer: number; layers: number },
): number | null {
  switch (source.kind) {
    case 'key': return resolveLayerHoverTarget(s.keymap, s.currentLayer, s.layers, source.row, source.col)
    case 'encoder': return resolveEncoderLayerHoverTarget(s.encoderLayout, s.currentLayer, s.layers, source.idx, source.dir)
    case 'panel': return previewableLayer(source.layer, s.currentLayer, s.layers)
  }
}

/** `layer` when the keyboard has it and it isn't `currentLayer`, else null. */
function previewableLayer(layer: number, currentLayer: number, layers: number): number | null {
  if (layer < 0 || layer >= layers || layer === currentLayer) return null
  return layer
}

/** Target layer of the key at (row, col) on `currentLayer`, read from the
 *  raw keymap value so a Key Label pack's remapped legend never changes
 *  the answer. */
export function resolveLayerHoverTarget(
  keymap: Map<string, number>,
  currentLayer: number,
  layers: number,
  row: number,
  col: number,
): number | null {
  return layerOfCode(keymap.get(`${currentLayer},${row},${col}`), currentLayer, layers)
}

/** Encoder analogue of `resolveLayerHoverTarget`, for direction `dir`
 *  (0 = CW, 1 = CCW) of encoder `idx`. */
export function resolveEncoderLayerHoverTarget(
  encoderLayout: Map<string, number>,
  currentLayer: number,
  layers: number,
  idx: number,
  dir: number,
): number | null {
  return layerOfCode(encoderLayout.get(`${currentLayer},${idx},${dir}`), currentLayer, layers)
}

/** `set` with `key` in it exactly when `present`; `set` itself when that
 *  already holds, a copy otherwise. */
function withMember(set: Set<string>, key: string, present: boolean): Set<string> {
  if (set.has(key) === present) return set
  const next = new Set(set)
  if (present) next.add(key)
  else next.delete(key)
  return next
}

/** What `KeyboardWidget` draws for an encoder missing from its map. */
const NO_ENCODER_KEYCODES: [string, string] = ['KC_NO', 'KC_NO']

export function useLayerHoverPreview({
  layers, currentLayer, keymap, encoderLayout, encoderCount, isRemapped, remapLabel,
  deviceKey, raw, disabled, surfaceKey, realKeycodes, realRemappedKeys, realEncoderKeycodes, realRemappedEncoders,
  timing, onLayerChange,
}: UseLayerHoverPreviewOptions): UseLayerHoverPreviewReturn {
  const { target, show, showNow, hide } = useSharedHoverBubble<PreviewTarget>()

  const previewLayer = target
    && isStartedUnder(target, { currentLayer, keymap, encoderLayout, deviceKey, surfaceKey, disabled })
    ? target.layer
    : null
  const panelPreviewShown = previewLayer !== null && target?.source.kind === 'panel'

  // Read through a ref so the hover callbacks stay referentially stable —
  // they reach every memoized key and encoder widget, and a new function on each
  // keymap edit, layer switch or settings change would re-render the whole board.
  const latestRef = useLatestRef({
    layers, currentLayer, keymap, encoderLayout, deviceKey, surfaceKey, disabled, delayMs: timing?.delayMs, onLayerChange,
    target,
  })

  // The pending auto-switch. A new hover or the end of the hover drops it
  // at once: the old preview stays on screen while a new one waits for its
  // dwell, and a hide only reaches the effect below after the commit.
  const autoSwitchTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null)
  const cancelAutoSwitch = useCallback(() => {
    if (autoSwitchTimerRef.current === null) return
    clearTimeout(autoSwitchTimerRef.current)
    autoSwitchTimerRef.current = null
  }, [])
  // The shown preview whose switch a hover dropped. It stays dropped until
  // another preview shows, so a timing change that re-runs the effect
  // below can't start it again.
  const droppedTargetRef = useRef<PreviewTarget | null>(null)
  const dropAutoSwitch = useCallback(() => {
    droppedTargetRef.current = latestRef.current.target
    cancelAutoSwitch()
  }, [latestRef, cancelAutoSwitch])

  // True from the first visible panel preview until `end` or a key /
  // encoder hover, so the next number switches without a dwell, also after
  // the current layer's number hid the preview. It is set in a layout
  // effect, inside the commit, so no pointer event can run `end` between
  // the commit and the set.
  const panelSweepRef = useRef(false)
  useLayoutEffect(() => {
    if (panelPreviewShown) panelSweepRef.current = true
  }, [panelPreviewShown])

  const end = useCallback(() => {
    panelSweepRef.current = false
    dropAutoSwitch()
    hide()
  }, [hide, dropAutoSwitch])

  const showFrom = useCallback((source: LayerHoverSource) => {
    dropAutoSwitch()
    const s = latestRef.current
    const fast = source.kind === 'panel' && panelSweepRef.current
    if (source.kind !== 'panel') panelSweepRef.current = false
    const layer = s.disabled ? null : resolveSourceLayer(source, s)
    if (layer === null) {
      hide()
      return
    }
    const next: PreviewTarget = {
      layer, source, currentLayer: s.currentLayer, keymap: s.keymap, encoderLayout: s.encoderLayout,
      deviceKey: s.deviceKey, surfaceKey: s.surfaceKey,
    }
    if (fast) showNow(next)
    else show(next, s.delayMs)
  }, [latestRef, show, showNow, hide, dropAutoSwitch])

  const onKeyHover = useCallback((key: KleKey) => {
    showFrom({ kind: 'key', row: key.row, col: key.col })
  }, [showFrom])

  const onEncoderHover = useCallback((idx: number, dir: number) => {
    showFrom({ kind: 'encoder', idx, dir })
  }, [showFrom])

  const onLayerHover = useCallback((layer: number) => {
    showFrom({ kind: 'panel', layer })
  }, [showFrom])

  useHideOnChange(end, [currentLayer, keymap, encoderLayout, deviceKey, surfaceKey, disabled])

  const autoSwitchMs = timing?.autoSwitch ? timing.autoSwitchMs : null
  // Counts from the moment a preview shows; another target (a new hover,
  // the panel's next number) starts the count again, and anything that
  // drops the preview, a new hover or unmounting stops it. The preview and
  // the inputs are checked once more when it fires, since they can change
  // between a commit and the effect that would have stopped it.
  useEffect(() => {
    if (autoSwitchMs === null || previewLayer === null || target === null) return
    if (target === droppedTargetRef.current) return
    const shown = target
    autoSwitchTimerRef.current = setTimeout(() => {
      autoSwitchTimerRef.current = null
      const s = latestRef.current
      const change = s.onLayerChange
      if (!change || s.target !== shown || !isStartedUnder(shown, s)
        || resolveSourceLayer(shown.source, s) !== shown.layer) return
      // Same as after a click: the panel's next number waits for a dwell.
      end()
      change(shown.layer)
    }, autoSwitchMs)
    return cancelAutoSwitch
  }, [autoSwitchMs, previewLayer, target, latestRef, end, cancelAutoSwitch])

  // Built once per shown preview (the builders are memoized on the
  // keymap / encoder layout / remap inputs), never per hover event.
  const built = useLayerKeycodes({
    keymap, encoderLayout, encoderCount, currentLayer: previewLayer ?? 0,
    remapLabel: raw ? undefined : remapLabel, isRemapped: raw ? undefined : isRemapped,
    typingTestEffectiveLayer: 0, enabled: previewLayer !== null,
  })

  const source = previewLayer !== null && target ? target.source : null
  const previewPos = source?.kind === 'key' ? posKey(source.row, source.col) : null
  // Narrowed once to a real direction (0 = CW, 1 = CCW) so both encoder
  // memos below share one guard.
  const encoderSource = source?.kind === 'encoder' && (source.dir === 0 || source.dir === 1) ? source : null
  const encoderIdx = encoderSource ? encoderSource.idx : null
  const encoderDir = encoderSource ? (encoderSource.dir as 0 | 1) : null
  const builtRemapped = raw ? EMPTY_REMAPPED : built.remappedKeys
  const builtEncoderRemapped = raw ? EMPTY_REMAPPED : built.layerEncoderRemapped
  // Copies, so the maps cached by the builders are never mutated.
  const keycodes = useMemo(() => {
    const base = built.layerKeycodes
    if (previewPos === null || base.get(previewPos) === realKeycodes.get(previewPos)) return base
    const next = new Map(base)
    const real = realKeycodes.get(previewPos)
    if (real === undefined) next.delete(previewPos)
    else next.set(previewPos, real)
    return next
  }, [built.layerKeycodes, previewPos, realKeycodes])
  const remappedKeys = useMemo(
    () => (previewPos === null ? builtRemapped : withMember(builtRemapped, previewPos, realRemappedKeys.has(previewPos))),
    [builtRemapped, previewPos, realRemappedKeys],
  )
  // Only the hovered direction goes back to the real layer; the other one
  // keeps the target layer's keycode. The [CW, CCW] pair is copied too,
  // since the cached map shares its pairs.
  const encoderKeycodes = useMemo(() => {
    const base = built.layerEncoderKeycodes
    if (encoderIdx === null || encoderDir === null) return base
    const id = String(encoderIdx)
    const shown = base.get(id) ?? NO_ENCODER_KEYCODES
    const real = (realEncoderKeycodes.get(id) ?? NO_ENCODER_KEYCODES)[encoderDir]
    if (shown[encoderDir] === real) return base
    const pair: [string, string] = [shown[0], shown[1]]
    pair[encoderDir] = real
    return new Map(base).set(id, pair)
  }, [built.layerEncoderKeycodes, encoderIdx, encoderDir, realEncoderKeycodes])
  const remappedEncoders = useMemo(() => {
    if (encoderIdx === null || encoderDir === null) return builtEncoderRemapped
    const pos = encoderPosKey(encoderIdx, encoderDir)
    return withMember(builtEncoderRemapped, pos, realRemappedEncoders.has(pos))
  }, [builtEncoderRemapped, encoderIdx, encoderDir, realRemappedEncoders])

  return {
    previewLayer,
    keycodes,
    encoderKeycodes,
    remappedKeys,
    remappedEncoders,
    onKeyHover,
    onEncoderHover,
    onLayerHover,
    onHoverEnd: end,
    cancel: end,
  }
}
