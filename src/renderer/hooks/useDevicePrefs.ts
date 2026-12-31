// SPDX-License-Identifier: GPL-2.0-or-later

import { useCallback } from 'react'
import { useAppConfig } from './useAppConfig'
import { MIN_SCALE, MAX_SCALE } from '../components/editors/keymap-editor-types'
import { DEFAULT_DISPLAY_LINES, DEFAULT_FONT_SIZE } from '../typing-test/types'
import { clampZoomFactor } from '../../shared/types/app-config'
import { validateIpcPrefs, type ValidatedPrefs } from './device-prefs-validate'
import { unreadSettings, useDevicePrefsState } from './use-device-prefs-state'
import { useDevicePrefsDefaults } from './use-device-prefs-defaults'
import { useTypingTestPrefs } from './use-typing-test-prefs'
import { useDevicePrefsRemap } from './use-device-prefs-remap'
import { patched, takeWaiting, useDevicePrefsReload } from './use-device-prefs-reload'
import type { UseDevicePrefsReturn } from './device-prefs-types'
import type { KeyboardLayoutId } from '../data/keyboard-layouts'
import type { BasicViewType, SplitKeyMode } from '../../shared/types/app-config'
import type { PipetteSettings, PipetteSettingsPatch, ViewMode, ViewMatrixCell } from '../../shared/types/pipette-settings'
import { VIEW_ONLY_OPACITY_DEFAULT, LAYER_HOVER_PREVIEW_DELAY_MS, LAYER_HOVER_AUTO_SWITCH_MS, clampMs } from '../../shared/types/pipette-settings'

export type { KeyboardLayoutId, AutoLockMinutes, BasicViewType, SplitKeyMode } from './device-prefs-types'
export type { UseDevicePrefsReturn } from './device-prefs-types'

export function useDevicePrefs(): UseDevicePrefsReturn {
  const { config, set } = useAppConfig()

  const {
    defaultLayout, defaultAutoAdvance, defaultLayerPanelOpen, defaultBasicViewType, defaultSplitKeyMode, defaultQuickSelect,
    setDefaultLayout, setDefaultAutoAdvance, setDefaultLayerPanelOpen, setDefaultBasicViewType, setDefaultSplitKeyMode, setDefaultQuickSelect,
    autoLockTime, setAutoLockTime,
  } = useDevicePrefsDefaults({ config, set })

  const {
    layout, updateLayout,
    autoAdvance, updateAutoAdvance,
    layerPanelOpen, updateLayerPanelOpen,
    basicViewType, updateBasicViewType,
    splitKeyMode, updateSplitKeyMode,
    quickSelect, updateQuickSelect,
    keymapScale, updateKeymapScale,
    layerNames, updateLayerNames,
    typingTestResults, updateTypingTestResults, typingTestResultsRef,
    typingTestConfig, updateTypingTestConfig, typingTestConfigRef,
    typingTestMonkeytypeConfig, updateTypingTestMonkeytypeConfig,
    typingTestLanguage, updateTypingTestLanguage,
    typingTestViewOnly, updateTypingTestViewOnly,
    typingTestViewOnlyWindowSize, updateTypingTestViewOnlyWindowSize,
    typingTestViewOnlyAlwaysOnTop, updateTypingTestViewOnlyAlwaysOnTop,
    typingTestViewOnlyOpacity, updateTypingTestViewOnlyOpacity, typingTestViewOnlyOpacityRef,
    typingTestMemory, updateTypingTestMemory, typingTestMemoryRef,
    typingTestDisplayLines, updateTypingTestDisplayLines, typingTestDisplayLinesRef,
    typingTestFontSize, updateTypingTestFontSize, typingTestFontSizeRef,
    typingTestHideKeymap, updateTypingTestHideKeymap, typingTestHideKeymapRef,
    typingTestHideStatsRow, updateTypingTestHideStatsRow, typingTestHideStatsRowRef,
    typingTestHideControls, updateTypingTestHideControls, typingTestHideControlsRef,
    typingTestSaveUnnamed, updateTypingTestSaveUnnamed, typingTestSaveUnnamedRef,
    typingTestComparisonBaselines, updateTypingTestComparisonBaselines, typingTestComparisonBaselinesRef,
    typingTestSettingsPanelOpen, updateTypingTestSettingsPanelOpen, typingTestSettingsPanelOpenRef,
    typingRecordEnabled, updateTypingRecordEnabled, typingRecordEnabledRef,
    viewMode, updateViewMode, viewModeRef,
    keyEditorZoom, updateKeyEditorZoom, keyEditorZoomRef,
    viewMatrix, updateViewMatrix,
    viewMatrixWires, updateViewMatrixWires,
    layerHoverPreview, updateLayerHoverPreview,
    layerHoverPreviewDelayMs, updateLayerHoverPreviewDelayMs,
    layerHoverAutoSwitch, updateLayerHoverAutoSwitch,
    layerHoverAutoSwitchMs, updateLayerHoverAutoSwitchMs,
    entryHoverPreview, updateEntryHoverPreview,
    keycodeTabOrder, updateKeycodeTabOrder,
    appliedUid, setAppliedUid,
    uidRef, applySeqRef, unreadRef, readAgainRef, patchTrackerRef,
    savePrefs, writePrefs,
    applyValidated,
  } = useDevicePrefsState({
    defaultLayout, defaultAutoAdvance, defaultLayerPanelOpen, defaultBasicViewType, defaultSplitKeyMode, defaultQuickSelect,
  })

  const setLayout = useCallback((id: KeyboardLayoutId) => {
    updateLayout(id)
    savePrefs({ keyboardLayout: id })
  }, [savePrefs, updateLayout])

  const setAutoAdvance = useCallback((enabled: boolean) => {
    updateAutoAdvance(enabled)
    savePrefs({ autoAdvance: enabled })
  }, [savePrefs, updateAutoAdvance])

  const setLayerPanelOpen = useCallback((open: boolean) => {
    updateLayerPanelOpen(open)
    savePrefs({ layerPanelOpen: open })
  }, [savePrefs, updateLayerPanelOpen])

  const setBasicViewType = useCallback((type: BasicViewType) => {
    updateBasicViewType(type)
    savePrefs({ basicViewType: type })
  }, [savePrefs, updateBasicViewType])

  const setSplitKeyMode = useCallback((mode: SplitKeyMode) => {
    updateSplitKeyMode(mode)
    savePrefs({ splitKeyMode: mode })
  }, [savePrefs, updateSplitKeyMode])

  const setQuickSelect = useCallback((enabled: boolean) => {
    updateQuickSelect(enabled)
    savePrefs({ quickSelect: enabled })
  }, [savePrefs, updateQuickSelect])

  const setKeymapScale = useCallback((scale: number) => {
    const clamped = Math.max(MIN_SCALE, Math.min(MAX_SCALE, scale))
    const rounded = Math.round(clamped * 10) / 10
    updateKeymapScale(rounded)
    savePrefs({ keymapScale: rounded })
  }, [savePrefs, updateKeymapScale])

  const {
    addTypingTestResult,
    renameTypingTestResult,
    deleteTypingTestResult,
    setTypingTestConfig,
    setTypingTestLanguage,
    setTypingTestViewOnly,
    setTypingTestViewOnlyWindowSize,
    setTypingTestViewOnlyAlwaysOnTop,
    setTypingTestViewOnlyOpacity,
    setTypingTestMemory,
    setTypingTestDisplayLines,
    setTypingTestFontSize,
    setTypingTestHideKeymap,
    setTypingTestHideStatsRow,
    setTypingTestHideControls,
    setTypingTestSaveUnnamed,
    setTypingTestComparisonBaseline,
    setTypingTestSettingsPanelOpen,
    setTypingRecordEnabled,
  } = useTypingTestPrefs({
    typingTestResultsRef, updateTypingTestResults,
    typingTestConfigRef, updateTypingTestConfig, updateTypingTestMonkeytypeConfig,
    updateTypingTestLanguage,
    updateTypingTestViewOnly,
    updateTypingTestViewOnlyWindowSize,
    updateTypingTestViewOnlyAlwaysOnTop,
    typingTestViewOnlyOpacityRef, updateTypingTestViewOnlyOpacity,
    typingTestMemoryRef, updateTypingTestMemory,
    typingTestDisplayLinesRef, updateTypingTestDisplayLines,
    typingTestFontSizeRef, updateTypingTestFontSize,
    typingTestHideKeymapRef, updateTypingTestHideKeymap,
    typingTestHideStatsRowRef, updateTypingTestHideStatsRow,
    typingTestHideControlsRef, updateTypingTestHideControls,
    typingTestSaveUnnamedRef, updateTypingTestSaveUnnamed,
    typingTestComparisonBaselinesRef, updateTypingTestComparisonBaselines,
    typingTestSettingsPanelOpenRef, updateTypingTestSettingsPanelOpen,
    typingRecordEnabledRef, updateTypingRecordEnabled,
    savePrefs,
  })

  const setViewMode = useCallback((mode: ViewMode) => {
    if (viewModeRef.current === mode) return
    updateViewMode(mode)
    savePrefs({ viewMode: mode })
  }, [savePrefs, updateViewMode])

  /** `undefined` resets to physical matrix order — clears every override. */
  const setViewMatrix = useCallback((next: Record<string, ViewMatrixCell> | undefined, reset?: boolean) => {
    updateViewMatrix(next)
    const unread = unreadRef.current.get(uidRef.current)
    if (reset && unread) unread.matrixReset = true
    savePrefs({ viewMatrix: next ?? null })
  }, [savePrefs, updateViewMatrix])

  const setViewMatrixWires = useCallback((next: boolean) => {
    updateViewMatrixWires(next)
    // Always sent explicitly so turning the toggle off persists `false`.
    savePrefs({ viewMatrixWires: next })
  }, [savePrefs, updateViewMatrixWires])

  const setLayerHoverPreview = useCallback((enabled: boolean) => {
    updateLayerHoverPreview(enabled)
    savePrefs({ layerHoverPreview: enabled })
  }, [savePrefs, updateLayerHoverPreview])

  const setLayerHoverPreviewDelayMs = useCallback((ms: number) => {
    const clamped = clampMs(ms, LAYER_HOVER_PREVIEW_DELAY_MS)
    updateLayerHoverPreviewDelayMs(clamped)
    savePrefs({ layerHoverPreviewDelayMs: clamped })
  }, [savePrefs, updateLayerHoverPreviewDelayMs])

  const setLayerHoverAutoSwitch = useCallback((enabled: boolean) => {
    updateLayerHoverAutoSwitch(enabled)
    savePrefs({ layerHoverAutoSwitch: enabled })
  }, [savePrefs, updateLayerHoverAutoSwitch])

  const setLayerHoverAutoSwitchMs = useCallback((ms: number) => {
    const clamped = clampMs(ms, LAYER_HOVER_AUTO_SWITCH_MS)
    updateLayerHoverAutoSwitchMs(clamped)
    savePrefs({ layerHoverAutoSwitchMs: clamped })
  }, [savePrefs, updateLayerHoverAutoSwitchMs])

  const setEntryHoverPreview = useCallback((enabled: boolean) => {
    updateEntryHoverPreview(enabled)
    savePrefs({ entryHoverPreview: enabled })
  }, [savePrefs, updateEntryHoverPreview])

  const setKeycodeTabOrder = useCallback((order: string[] | undefined) => {
    updateKeycodeTabOrder(order)
    savePrefs({ keycodeTabOrder: order ?? null })
  }, [savePrefs, updateKeycodeTabOrder])

  const setKeyEditorZoom = useCallback((zoom: number) => {
    const clamped = clampZoomFactor(zoom)
    if (keyEditorZoomRef.current === clamped) return
    updateKeyEditorZoom(clamped)
    savePrefs({ keyEditorZoom: clamped })
  }, [savePrefs, updateKeyEditorZoom])

  const validatePrefs = useCallback(
    (raw: PipetteSettings | null) => validateIpcPrefs(raw, defaultLayout, defaultAutoAdvance, defaultLayerPanelOpen, defaultBasicViewType, defaultSplitKeyMode, defaultQuickSelect),
    [defaultLayout, defaultAutoAdvance, defaultLayerPanelOpen, defaultBasicViewType, defaultSplitKeyMode, defaultQuickSelect],
  )

  const { holdSyncReload } = useDevicePrefsReload({
    uidRef, applySeqRef, appliedUid, patchTrackerRef, validate: validatePrefs, applyValidated,
    unreadRef, readAgainRef, writePrefs,
  })

  /** What is shown while the settings of a keyboard are not held. */
  const unheldPrefs = useCallback((): ValidatedPrefs => ({
    keyboardLayout: defaultLayout,
    autoAdvance: defaultAutoAdvance,
    layerPanelOpen: defaultLayerPanelOpen,
    basicViewType: defaultBasicViewType,
    splitKeyMode: defaultSplitKeyMode,
    quickSelect: defaultQuickSelect,
    keymapScale: 1,
    layerNames: [],
    typingTestResults: [],
    typingTestViewOnly: false,
    typingTestViewOnlyAlwaysOnTop: false,
    typingTestViewOnlyOpacity: VIEW_ONLY_OPACITY_DEFAULT,
    typingTestDisplayLines: DEFAULT_DISPLAY_LINES,
    typingTestFontSize: DEFAULT_FONT_SIZE,
    typingTestHideKeymap: false,
    typingTestHideStatsRow: false,
    typingTestHideControls: false,
    typingTestSaveUnnamed: true,
    typingTestComparisonBaselines: {},
    typingTestSettingsPanelOpen: true,
    typingRecordEnabled: false,
    viewMode: 'editor',
    viewMatrixWires: false,
    layerHoverPreview: true,
    layerHoverPreviewDelayMs: LAYER_HOVER_PREVIEW_DELAY_MS.default,
    layerHoverAutoSwitch: false,
    layerHoverAutoSwitchMs: LAYER_HOVER_AUTO_SWITCH_MS.default,
    entryHoverPreview: true,
  }), [defaultLayout, defaultAutoAdvance, defaultLayerPanelOpen, defaultBasicViewType, defaultSplitKeyMode, defaultQuickSelect])

  /** `uid` is the keyboard changes are made on from now on; '' (none, a
   *  dummy keyboard, a file without a uid) saves nowhere. Until
   *  `applyDevicePrefs` has read its settings, the changes wait on the
   *  defaults, so none carries values of the keyboard before. */
  const followKeyboard = useCallback((uid: string) => {
    if (uid === uidRef.current) return
    uidRef.current = uid
    applySeqRef.current++
    setAppliedUid(null)
    if (!uid) return
    const unread = unreadRef.current.get(uid) ?? unreadSettings()
    unreadRef.current.set(uid, unread)
    applyValidated(patched(unheldPrefs(), unread.changes))
  }, [applyValidated, unheldPrefs])

  const applyDevicePrefs = useCallback(async (uid: string) => {
    followKeyboard(uid)
    setAppliedUid(null)
    const seq = ++applySeqRef.current

    let prefs: ValidatedPrefs | null = null
    let failed = false
    try {
      prefs = validatePrefs(await window.vialAPI.pipetteSettingsGet(uid))
    } catch {
      // IPC failure — fall through to defaults
      failed = true
    }
    if (applySeqRef.current !== seq) {
      // Another keyboard is shown: what waits for this one is still saved.
      if (!failed && uidRef.current !== uid) {
        const changes = takeWaiting(unreadRef.current, uid, prefs)
        if (Object.keys(changes).length > 0) writePrefs(uid, changes)
      }
      return
    }
    let changes: PipetteSettingsPatch = {}
    if (!failed) changes = takeWaiting(unreadRef.current, uid, prefs)
    else if (!unreadRef.current.has(uid)) unreadRef.current.set(uid, unreadSettings())

    const resolved: ValidatedPrefs = prefs ?? unheldPrefs()
    // The changes not saved yet show on top.
    applyValidated(patched(resolved, unreadRef.current.get(uid)?.changes ?? changes))
    setAppliedUid(uid)
    if (Object.keys(changes).length > 0) writePrefs(uid, changes)

    if (!prefs) {
      // Defaults stay in memory; only the keyboard's directory is created:
      // the directory alone marks the keyboard as stored here.
      void window.vialAPI.pipetteSettingsEnsureDir(uid).catch(() => {})
    }
  }, [followKeyboard, applyValidated, validatePrefs, unheldPrefs, writePrefs])

  /** Saves what was changed on a keyboard that was left before its
   *  preferences were applied; nothing is shown. */
  const saveWaitingPrefs = useCallback(async (uid: string) => {
    if (uidRef.current === uid || !unreadRef.current.has(uid)) return
    try {
      const prefs = validatePrefs(await window.vialAPI.pipetteSettingsGet(uid))
      // Opened again meanwhile: its preferences take what waits.
      if (uidRef.current === uid) return
      const changes = takeWaiting(unreadRef.current, uid, prefs)
      if (Object.keys(changes).length > 0) writePrefs(uid, changes)
    } catch {
      // They keep waiting for the next connect.
    }
  }, [validatePrefs, writePrefs])

  /** `uid` is the keyboard the names are of; `edited` the layers this change
   *  names, the others keeping a stored name not read yet. */
  const setLayerNames = useCallback((names: string[], uid?: string, edited?: readonly number[]) => {
    if (uid !== undefined) followKeyboard(uid)
    const unread = unreadRef.current.get(uidRef.current)
    if (unread) {
      for (const layer of edited ?? names.flatMap((name, i) => (name ? [i] : []))) unread.editedLayers.add(layer)
    }
    updateLayerNames(names)
    savePrefs({ layerNames: names })
  }, [followKeyboard, savePrefs, updateLayerNames])

  const {
    remapLabel,
    isRemapped,
    remapKind,
    activeRewriteTable,
    activeLayoutName,
    pickerRemapLabel,
  } = useDevicePrefsRemap(layout)

  return {
    layout,
    autoAdvance,
    layerPanelOpen,
    basicViewType,
    splitKeyMode,
    quickSelect,
    keymapScale,
    layerNames,
    typingTestResults,
    typingTestConfig,
    typingTestMonkeytypeConfig,
    typingTestLanguage,
    typingTestViewOnly,
    typingTestViewOnlyWindowSize,
    typingTestViewOnlyAlwaysOnTop,
    typingTestViewOnlyOpacity,
    typingTestMemory,
    typingTestDisplayLines,
    typingTestFontSize,
    typingTestHideKeymap,
    typingTestHideStatsRow,
    typingTestHideControls,
    typingTestSaveUnnamed,
    typingTestComparisonBaselines,
    typingTestSettingsPanelOpen,
    typingRecordEnabled,
    viewMode,
    keyEditorZoom,
    viewMatrix,
    viewMatrixWires,
    layerHoverPreview,
    layerHoverPreviewDelayMs,
    layerHoverAutoSwitch,
    layerHoverAutoSwitchMs,
    entryHoverPreview,
    keycodeTabOrder,
    appliedUid,
    setLayout,
    setAutoAdvance,
    setLayerPanelOpen,
    setBasicViewType,
    setSplitKeyMode,
    setQuickSelect,
    setKeymapScale,
    setLayerNames,
    addTypingTestResult,
    renameTypingTestResult,
    deleteTypingTestResult,
    setTypingTestConfig,
    setTypingTestLanguage,
    setTypingTestViewOnly,
    setTypingTestViewOnlyWindowSize,
    setTypingTestViewOnlyAlwaysOnTop,
    setTypingTestViewOnlyOpacity,
    setTypingTestMemory,
    setTypingTestDisplayLines,
    setTypingTestFontSize,
    setTypingTestHideKeymap,
    setTypingTestHideStatsRow,
    setTypingTestHideControls,
    setTypingTestSaveUnnamed,
    setTypingTestComparisonBaseline,
    setTypingTestSettingsPanelOpen,
    setTypingRecordEnabled,
    setViewMode,
    setViewMatrix,
    setViewMatrixWires,
    setLayerHoverPreview,
    setLayerHoverPreviewDelayMs,
    setLayerHoverAutoSwitch,
    setLayerHoverAutoSwitchMs,
    setEntryHoverPreview,
    setKeycodeTabOrder,
    setKeyEditorZoom,
    defaultLayout,
    defaultAutoAdvance,
    defaultLayerPanelOpen,
    defaultBasicViewType,
    defaultSplitKeyMode,
    defaultQuickSelect,
    setDefaultLayout,
    setDefaultAutoAdvance,
    setDefaultLayerPanelOpen,
    setDefaultBasicViewType,
    setDefaultSplitKeyMode,
    setDefaultQuickSelect,
    autoLockTime,
    setAutoLockTime,
    followKeyboard,
    applyDevicePrefs,
    saveWaitingPrefs,
    holdSyncReload,
    remapLabel,
    isRemapped,
    remapKind,
    activeRewriteTable,
    activeLayoutName,
    pickerRemapLabel,
  }
}
