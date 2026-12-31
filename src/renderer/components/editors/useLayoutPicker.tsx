// SPDX-License-Identifier: GPL-2.0-or-later

// Owns the picker panel's "Keyboard" tab state — browsing a connected
// device, probing another detected device, or loading a saved/exported
// layout file — plus the derived keycode data it renders. Returns the
// fully-wired JSX (via `LayoutPickerContent`) so KeymapEditor only needs
// to thread it into `TabbedKeycodes`' `keyboardPickerContent` prop.

import { useState, useCallback, useEffect, useMemo, useRef } from 'react'
import { useSharedHoverBubble } from '../../hooks/use-shared-hover-bubble'
import { useKeyboardSettingsReader } from '../../hooks/use-keyboard-settings-reader'
import { affectsStoredKeyboards, useSyncUnitApplied } from '../../hooks/use-sync-unit-applied'
import { useTranslation } from 'react-i18next'
import { serialize, findKeycode, getProtocol } from '../../../shared/keycodes/keycodes'
import { convertKeycode } from '../../../shared/keycodes/convert-keycode'
import type { Keycode } from '../../../shared/keycodes/keycodes'
import { parseKle } from '../../../shared/kle/kle-parser'
import { encoderIndices } from '../../../shared/kle/definition-layout'
import { decodeLayoutOptions } from '../../../shared/kle/layout-options'
import { posKey } from '../../../shared/kle/pos-key'
import { filterSelectableKeys } from './selectable-keys'
import { sortKeysByViewMatrix } from './view-matrix'
import { isVilFile, isVilFileV1, recordToMap, deriveLayerCount } from '../../../shared/vil-file'
import { vilForKeyboard } from '../../../shared/vil-protocol'
import type { KleKey, KeyboardLayout } from '../../../shared/kle/types'
import type { DeviceInfo } from '../../../shared/types/protocol'
import type { StoredKeyboardInfo } from '../../../shared/types/sync'
import type { SnapshotMeta } from '../../../shared/types/snapshot-store'
import { LayoutPickerContent } from './LayoutPickerContent'
import type { PickerData, PickerFileData } from './keymap-editor-types'

export interface UseLayoutPickerOptions {
  layout: KeyboardLayout | null
  layers: number
  layerNames?: string[]
  keymap: Map<string, number>
  effectiveLayoutOptions: Map<number, number>
  /** The editor's single ordered key domain (`KeymapEditor`'s hoisted
   *  `sortKeysByViewMatrix(selectableKeys, viewMatrix)`) — the live-device
   *  source falls back to this by construction, sharing identity with the
   *  paste target's domain. */
  advancableKeys: KleKey[]
  remapLabel?: (qmkId: string) => string
  scale: number
  onScaleChange?: (delta: number) => void
  devices?: DeviceInfo[]
  connectedDevice?: DeviceInfo | null
  onDeviceListActiveChange?: (active: boolean) => void
  selectedKey: { row: number; col: number } | null
  selectedEncoder: { idx: number; dir: number } | null
  /** Omit to make the Keyboard tab's keyboard-as-picker completely
   *  non-interactive (simulation tab read-only enforcement): clicking a
   *  key there normally either pastes into whatever
   *  `selectedKey`/`selectedEncoder` is (shared state, so
   *  still reachable even while THIS surface shows nothing selected) or
   *  starts a picker multi-select. `handlePickerKeyClick` falls through to
   *  a no-op when both this and `handlePickerMultiSelect` are omitted. */
  handleKeycodeSelect?: (kc: Pick<Keycode, 'qmkId'>) => Promise<void>
  handlePickerMultiSelect?: (
    index: number,
    keycode: number,
    event: { ctrlKey: boolean; shiftKey: boolean },
    tabKeycodeNumbers: number[],
  ) => void
  pickerSelectedIndices: Set<number>
  clearPickerSelection: () => void
  buildKeycodesForLayer: (layer: number) => { keycodes: Map<string, string>; remapped: Set<string> }
  buildEncoderKeycodesForLayer: (layer: number) => Map<string, [string, string]>
}

export interface UseLayoutPickerReturn {
  layoutPickerContent: React.ReactNode
  /** Wired to `TabbedKeycodes`' `onKeyboardTabVisibleChange`: the tab's
   *  content stays mounted while hidden, so only `TabbedKeycodes` knows
   *  whether it is on screen. */
  setKeyboardTabVisible: (visible: boolean) => void
}

// Encoder indices can be sparse, so this walks the parsed layout's actual
// indices rather than a dense 0..encoderCount-1 range.
function buildEncoderKeycodesMap(
  layout: KeyboardLayout,
  encMap: Map<string, number>,
  layerCount: number,
  remap: (qmkId: string) => string,
): Map<string, [string, string]> {
  const encoderKeycodes = new Map<string, [string, string]>()
  for (const i of encoderIndices(layout)) {
    for (let layer = 0; layer < layerCount; layer++) {
      const cw = encMap.get(`${layer},${i},0`) ?? 0
      const ccw = encMap.get(`${layer},${i},1`) ?? 0
      encoderKeycodes.set(`${layer},${i}`, [remap(serialize(cw)), remap(serialize(ccw))])
    }
  }
  return encoderKeycodes
}

export function useLayoutPicker({
  layout, layers, layerNames, keymap, effectiveLayoutOptions, advancableKeys, remapLabel, scale, onScaleChange,
  devices, connectedDevice, onDeviceListActiveChange,
  selectedKey, selectedEncoder, handleKeycodeSelect, handlePickerMultiSelect,
  pickerSelectedIndices, clearPickerSelection,
  buildKeycodesForLayer, buildEncoderKeycodesForLayer,
}: UseLayoutPickerOptions): UseLayoutPickerReturn {
  const { t } = useTranslation()

  const [pickerLayer, setPickerLayer] = useState(0)
  const [pickerSource, setPickerSource] = useState<'file' | 'device'>('device')
  const [pickerFileData, setPickerFileData] = useState<PickerFileData>(null)
  const [storedKeyboards, setStoredKeyboards] = useState<StoredKeyboardInfo[]>([])
  const [selectedFileUid, setSelectedFileUid] = useState<string | null>(null)
  const [storedEntries, setStoredEntries] = useState<SnapshotMeta[]>([])
  const [fileBrowseView, setFileBrowseView] = useState<'list' | 'entries'>('list')
  const [pickerLoadError, setPickerLoadError] = useState<string | null>(null)
  const [probeStatus, setProbeStatus] = useState<'idle' | 'probing' | 'error'>('idle')
  const [deviceBrowsing, setDeviceBrowsing] = useState(true)
  const [keyboardTabVisible, setKeyboardTabVisible] = useState(false)
  const [pickerScale, setPickerScale] = useState<number | undefined>(undefined)
  // Canonicalized shared bubble (same BUBBLE_BASE skin, computeBubblePosition
  // viewport clamping, and 300ms open delay as the canonical `Tooltip`)
  // rather than a per-key `Tooltip` wrap — the picker keyboard renders
  // every key of the layout at once purely for hover, so one shared
  // bubble covers it the same way TabbedKeycodes/PopoverTabKey do.
  const { target: pickerTooltip, show: showPickerTooltip, hide: handlePickerHoverEnd } = useSharedHoverBubble<{ keycode: string; rect: DOMRect }>()
  const pickerContainerRef = useRef<HTMLDivElement>(null)

  const handlePickerHover = useCallback((_key: KleKey, keycode: string, rect: DOMRect) => {
    showPickerTooltip({ keycode, rect })
  }, [showPickerTooltip])

  // --- Notify parent when device list browsing state changes ---
  // Active only while the device list is actually on screen: the parent lists
  // USB devices every second while this is true, even when connected. The
  // cleanup resets it when the editor unmounts (e.g. switching to Analyze).
  useEffect(() => {
    onDeviceListActiveChange?.(pickerSource === 'device' && deviceBrowsing && keyboardTabVisible)
    return () => { onDeviceListActiveChange?.(false) }
  }, [pickerSource, deviceBrowsing, keyboardTabVisible, onDeviceListActiveChange])

  // A sync merge of the loaded keyboard's settings re-reads its zoom. Read
  // paths (file load, probe, this reload) set the state directly; only the
  // user's zoom (`changePickerScale`) saves.
  //
  // Every zoom change bumps `scaleSeqRef` (a user zoom or reset, a sync
  // reload, the start of a load or probe). A load or probe applies the zoom
  // it read only if nothing bumped it since it started, so a slow read never
  // replaces a newer zoom. `scaleUidRef` is the uid whose zoom is shown.
  // A probe that fails gives its bump back (see `handleProbeDevice`).
  const scaleSeqRef = useRef(0)
  const scaleUidRef = useRef<string | undefined>(undefined)
  // The zoom the latest file load read, with the counter value the load
  // started at, so a probe that fails after the read can still apply it.
  const loadScaleRef = useRef<{ seq: number; scale: number } | null>(null)
  const pickerFileUid = pickerFileData?.uid
  const { trackWrite: trackScaleWrite } = useKeyboardSettingsReader(pickerFileUid ?? null, (prefs) => {
    if (prefs?.keymapScale == null) return
    scaleSeqRef.current++
    setPickerScale(prefs.keymapScale)
  }, { initialRead: false })

  const changePickerScale = useCallback((next: number | undefined) => {
    scaleSeqRef.current++
    setPickerScale(next)
    if (next == null) scaleUidRef.current = undefined
    if (next == null || !pickerFileUid) return
    // PATCH only keymapScale so this can't clobber other fields on the
    // target keyboard's settings.
    trackScaleWrite(window.vialAPI.pipetteSettingsPatch(pickerFileUid, { keymapScale: next })).catch(() => {})
  }, [pickerFileUid, trackScaleWrite])

  // --- Layout picker: stored keyboards browsing ---
  // Bumped when a sync merge renamed keyboards or rewrote the browsed
  // keyboard's snapshots; the loaded layout and picker state stay as they are.
  const [storedKeyboardsSeq, setStoredKeyboardsSeq] = useState(0)
  const [storedEntriesSeq, setStoredEntriesSeq] = useState(0)
  useSyncUnitApplied(
    affectsStoredKeyboards,
    () => setStoredKeyboardsSeq((n) => n + 1),
  )
  useSyncUnitApplied(
    (unit) => selectedFileUid !== null && unit === `keyboards/${selectedFileUid}/snapshots`,
    () => setStoredEntriesSeq((n) => n + 1),
  )

  useEffect(() => {
    if (pickerSource !== 'file') return
    let cancelled = false
    window.vialAPI.listStoredKeyboards().then((list) => { if (!cancelled) setStoredKeyboards(list) }).catch(() => {})
    return () => { cancelled = true }
  }, [pickerSource, storedKeyboardsSeq])

  useEffect(() => {
    if (!selectedFileUid) { setStoredEntries([]); return }
    let cancelled = false
    window.vialAPI.snapshotStoreList(selectedFileUid).then((r) => {
      if (!cancelled && r.success && r.entries) setStoredEntries(r.entries.filter((e) => !e.deletedAt && e.vilVersion !== 1))
    }).catch(() => {})
    return () => { cancelled = true }
  }, [selectedFileUid, storedEntriesSeq])

  // --- Layout picker file loading ---
  const loadPickerFromJson = useCallback((jsonStr: string) => {
    try {
      const file = JSON.parse(jsonStr)
      if (!isVilFile(file)) {
        setPickerLoadError(t('error.loadFailed'))
        return false
      }
      if (isVilFileV1(file) || !file.definition) {
        setPickerLoadError(t('error.vilV1NotSupported'))
        return false
      }
      const parsed = { ...vilForKeyboard(file, getProtocol()), definition: file.definition }
      const fileLayout = parseKle(parsed.definition.layouts.keymap)
      const fileKeymap = recordToMap(parsed.keymap)
      const fileLayers = deriveLayerCount(parsed.keymap)
      const remap = remapLabel ?? ((id: string) => id)
      const encoderKeycodes = parsed.encoderLayout
        ? buildEncoderKeycodesMap(fileLayout, recordToMap(parsed.encoderLayout), fileLayers, remap)
        : new Map<string, [string, string]>()
      const fileUid = typeof parsed.uid === 'string' ? parsed.uid : undefined
      setPickerFileData({
        layout: fileLayout, keymap: fileKeymap, layers: fileLayers, encoderKeycodes,
        layoutOptions: parsed.definition.layouts?.labels
          ? decodeLayoutOptions(parsed.layoutOptions ?? 0, parsed.definition.layouts.labels) : new Map(),
        name: parsed.definition.name ?? 'File', layerNames: parsed.layerNames, uid: fileUid,
      })
      const seq = ++scaleSeqRef.current
      scaleUidRef.current = fileUid
      if (fileUid) {
        window.vialAPI.pipetteSettingsGet(fileUid).then((prefs) => {
          if (prefs?.keymapScale == null) return
          loadScaleRef.current = { seq, scale: prefs.keymapScale }
          if (scaleSeqRef.current === seq) setPickerScale(prefs.keymapScale)
        }).catch(() => {})
      } else {
        setPickerScale(undefined)
      }
      setPickerLayer(0)
      setFileBrowseView('list')
      return true
    } catch {
      setPickerLoadError(t('error.loadFailed'))
      return false
    }
  }, [remapLabel, t])

  const handleLoadPickerFile = useCallback(async () => {
    setPickerLoadError(null)
    const result = await window.vialAPI.loadLayout(t('editor.keymap.pickerLoadFile'), ['.pipette', '.vil'])
    if (!result.success || !result.data) {
      if (result.error !== 'cancelled') setPickerLoadError(t('error.loadFailed'))
      return
    }
    loadPickerFromJson(result.data)
  }, [t, loadPickerFromJson])

  const handleLoadSnapshotEntry = useCallback(async (uid: string, entryId: string) => {
    setPickerLoadError(null)
    const result = await window.vialAPI.snapshotStoreLoad(uid, entryId)
    if (!result.success || !result.data) {
      setPickerLoadError(t('error.loadFailed'))
      return
    }
    loadPickerFromJson(result.data)
  }, [t, loadPickerFromJson])

  // --- Device probe handler ---
  const handleProbeDevice = useCallback(async ({ vendorId, productId, serialNumber, path }: DeviceInfo) => {
    setProbeStatus('probing')
    const seq = ++scaleSeqRef.current
    try {
      const result = await window.vialAPI.probeDevice(vendorId, productId, serialNumber, path)
      const toKeyboard = (codes: Record<string, number>): Map<string, number> =>
        new Map(Object.entries(codes).map(([key, code]) => [key, convertKeycode(code, result.vialProtocol, getProtocol())]))
      const fileLayout = parseKle(result.definition.layouts.keymap)
      const fileKeymap = toKeyboard(result.keymap)
      const remap = remapLabel ?? ((id: string) => id)
      const encoderKeycodes = buildEncoderKeycodesMap(
        fileLayout,
        toKeyboard(result.encoderLayout),
        result.layers,
        remap,
      )
      let probeKeymapScale: number | undefined
      if (result.uid) {
        try {
          const prefs = await window.vialAPI.pipetteSettingsGet(result.uid)
          if (prefs?.keymapScale != null) probeKeymapScale = prefs.keymapScale
        } catch { /* best-effort */ }
      }
      // A zoom change during the probe matters only when it was for the
      // keyboard being probed (the one already shown).
      if (scaleSeqRef.current === seq || scaleUidRef.current !== result.uid) setPickerScale(probeKeymapScale)
      scaleUidRef.current = result.uid
      setPickerFileData({
        layout: fileLayout, keymap: fileKeymap, layers: result.layers, encoderKeycodes,
        layoutOptions: result.definition.layouts?.labels
          ? decodeLayoutOptions(result.layoutOptions, result.definition.layouts.labels) : new Map(),
        name: result.name, uid: result.uid,
      })
      setPickerLayer(0)
      setProbeStatus('idle')
    } catch {
      // A failed probe shows nothing new, so unless another zoom change came
      // after it, its bump is undone: a file load started just before it
      // then applies its zoom when its read lands, or here if the read
      // landed during the probe.
      if (scaleSeqRef.current === seq) {
        scaleSeqRef.current = seq - 1
        const held = loadScaleRef.current
        if (held?.seq === seq - 1) setPickerScale(held.scale)
      }
      setProbeStatus('error')
    }
  }, [remapLabel])

  // --- Device list for probe picker (includes connected device) ---
  const isConnectedDevice = useCallback((d: DeviceInfo) => {
    return !!connectedDevice && d.vendorId === connectedDevice.vendorId && d.productId === connectedDevice.productId &&
      d.serialNumber === connectedDevice.serialNumber && d.path === connectedDevice.path
  }, [connectedDevice])

  const handleDeviceSelect = useCallback((d: DeviceInfo) => {
    if (isConnectedDevice(d)) {
      // Connected device → use existing keymap/layout (clear pickerFileData)
      setPickerFileData(null)
      changePickerScale(undefined)
      setPickerLayer(0)
      setDeviceBrowsing(false)
    } else {
      setDeviceBrowsing(false)
      handleProbeDevice(d)
    }
  }, [isConnectedDevice, handleProbeDevice, changePickerScale])

  // --- Layout picker keycodes ---
  const { keycodes: pickerKeycodes, remapped: pickerRemapped } = useMemo(
    () => buildKeycodesForLayer(pickerLayer), [buildKeycodesForLayer, pickerLayer])
  const pickerEncoderKeycodes = useMemo(
    () => buildEncoderKeycodesForLayer(pickerLayer), [buildEncoderKeycodesForLayer, pickerLayer])

  // A loaded file/probed device carries its own "layer,idx"-keyed encoder
  // map; slice the picker's current layer into the "idx"-keyed shape
  // KeyboardWidget consumes, so the preview shows the source keyboard's
  // encoder assignments instead of the live one's.
  const filePickerEncoderKeycodes = useMemo(() => {
    if (!pickerFileData) return pickerEncoderKeycodes
    const map = new Map<string, [string, string]>()
    for (const [key, pair] of pickerFileData.encoderKeycodes) {
      const [layer, idx] = key.split(',')
      if (Number(layer) === pickerLayer) map.set(idx, pair)
    }
    return map
  }, [pickerFileData, pickerLayer, pickerEncoderKeycodes])

  // Single ordered list every picker multi-select index is counted against.
  // Shares identity with the paste target's domain by construction (the
  // live-device branch IS `advancableKeys`); a loaded file/probed device has
  // no per-file view matrix, so that branch sorts in physical matrix order.
  const pickerSourceKeys = useMemo(() => (
    pickerFileData
      ? sortKeysByViewMatrix(filterSelectableKeys(pickerFileData.layout.keys, pickerFileData.layoutOptions), undefined)
      : advancableKeys
  ), [pickerFileData, advancableKeys])

  // Indices from an old source domain would point at different keys after a
  // layout / layout-option / view-matrix / picker-source swap.
  useEffect(() => { clearPickerSelection() }, [pickerSourceKeys, clearPickerSelection])

  // Build ordered keycode numbers for picker multi-select (Shift+click range).
  // Unmapped positions emit 0 (KC_NO) so indices stay aligned with the list.
  const pickerTabKeycodeNumbers = useMemo(() => {
    const sourceKeymap = pickerFileData ? pickerFileData.keymap : keymap
    return pickerSourceKeys.map((key) => sourceKeymap.get(`${pickerLayer},${key.row},${key.col}`) ?? 0)
  }, [pickerFileData, keymap, pickerLayer, pickerSourceKeys])

  const handlePickerKeyClick = useCallback((key: KleKey, _maskClicked: boolean, event?: { ctrlKey: boolean; shiftKey: boolean }) => {
    const sourceKeymap = pickerFileData ? pickerFileData.keymap : keymap
    const code = sourceKeymap.get(`${pickerLayer},${key.row},${key.col}`)
    if (code == null) return
    const isModified = event && (event.ctrlKey || event.shiftKey)
    if (handlePickerMultiSelect && (isModified || (!selectedKey && !selectedEncoder))) {
      const index = pickerSourceKeys.findIndex((k) => k.row === key.row && k.col === key.col)
      if (index >= 0) {
        handlePickerMultiSelect(index, code, { ctrlKey: !!event?.ctrlKey, shiftKey: !!event?.shiftKey }, pickerTabKeycodeNumbers)
        return
      }
      // A rendered key outside the selectable domain (e.g. an unselected
      // layout-option variant) cannot join a multi-select range
      if (isModified) return
    }
    // Always assign the full composite keycode (e.g. LT1(KC_SPC) as-is)
    const qmkId = serialize(code)
    const kc = findKeycode(qmkId) ?? { qmkId, label: qmkId, keycode: code }
    handleKeycodeSelect?.(kc)
  }, [keymap, pickerLayer, pickerFileData, pickerSourceKeys, handleKeycodeSelect, handlePickerMultiSelect, pickerTabKeycodeNumbers, selectedKey, selectedEncoder])

  // For file/device mode, build keycodes per-layer on the fly
  const filePickerKeycodes = useMemo(() => {
    if (!pickerFileData) return pickerKeycodes
    const remap = remapLabel ?? ((id: string) => id)
    const keycodes = new Map<string, string>()
    for (const [key, code] of pickerFileData.keymap) {
      const [l, r, c] = key.split(',')
      if (Number(l) === pickerLayer) keycodes.set(posKey(Number(r), Number(c)), remap(serialize(code)))
    }
    return keycodes
  }, [pickerFileData, pickerLayer, remapLabel, pickerKeycodes])

  // Convert picker selected indices to position strings for keyboard widget
  // highlight — same `pickerSourceKeys` domain the index came from.
  const pickerHighlightPositions = useMemo(() => {
    if (pickerSelectedIndices.size === 0) return undefined
    const positions = new Set<string>()
    for (const idx of pickerSelectedIndices) {
      const k = pickerSourceKeys[idx]
      if (k) positions.add(`${k.row},${k.col}`)
    }
    return positions.size > 0 ? positions : undefined
  }, [pickerSelectedIndices, pickerSourceKeys])

  // Layout picker: keyboard-as-keycode-picker shown inside the picker panel
  const pickerData: PickerData = pickerFileData
    ? { keys: pickerFileData.layout.keys, keycodes: pickerKeycodes, encoderKeycodes: filePickerEncoderKeycodes, remapped: pickerRemapped, layoutOpts: pickerFileData.layoutOptions, totalLayers: pickerFileData.layers, names: pickerFileData.layerNames }
    : { keys: layout?.keys ?? [], keycodes: pickerKeycodes, encoderKeycodes: pickerEncoderKeycodes, remapped: pickerRemapped, layoutOpts: effectiveLayoutOptions, totalLayers: layers, names: layerNames }

  const pickerEffectiveScale = pickerFileData ? (pickerScale ?? scale) : scale
  const activPickerKeycodes = pickerFileData ? filePickerKeycodes : pickerKeycodes

  const pickerBrowseMode = (pickerSource === 'device' && deviceBrowsing) || (pickerSource === 'file' && !pickerFileData)

  const layoutPickerContent = (
    <LayoutPickerContent
      pickerSource={pickerSource} deviceBrowsing={deviceBrowsing} probeStatus={probeStatus}
      devices={devices} isConnectedDevice={isConnectedDevice} handleDeviceSelect={handleDeviceSelect}
      pickerLoadError={pickerLoadError} fileBrowseView={fileBrowseView} setFileBrowseView={setFileBrowseView}
      setSelectedFileUid={setSelectedFileUid} setPickerLoadError={setPickerLoadError}
      storedKeyboards={storedKeyboards} selectedFileUid={selectedFileUid} storedEntries={storedEntries}
      handleLoadSnapshotEntry={handleLoadSnapshotEntry} handleLoadPickerFile={handleLoadPickerFile}
      pickerContainerRef={pickerContainerRef} pickerData={pickerData} activPickerKeycodes={activPickerKeycodes}
      pickerHighlightPositions={pickerHighlightPositions} pickerEffectiveScale={pickerEffectiveScale}
      pickerLayer={pickerLayer} pickerFileData={pickerFileData} handlePickerKeyClick={handlePickerKeyClick}
      handlePickerHover={handlePickerHover} handlePickerHoverEnd={handlePickerHoverEnd} pickerTooltip={pickerTooltip}
      setPickerSource={setPickerSource} setPickerLayer={setPickerLayer} setPickerFileData={setPickerFileData}
      setPickerScale={changePickerScale} setDeviceBrowsing={setDeviceBrowsing} setProbeStatus={setProbeStatus}
      pickerBrowseMode={pickerBrowseMode} onScaleChange={onScaleChange} clearPickerSelection={clearPickerSelection}
    />
  )

  return { layoutPickerContent, setKeyboardTabVisible }
}
