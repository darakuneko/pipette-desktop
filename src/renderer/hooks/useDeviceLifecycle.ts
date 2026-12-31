// SPDX-License-Identifier: GPL-2.0-or-later

import { useState, useCallback, useEffect, useRef } from 'react'
import { useTranslation } from 'react-i18next'
import { useAutoLock } from './useAutoLock'
import { isKeyboardDefinition, isVilFile, isVilFileV1, VILFILE_CURRENT_VERSION } from '../../shared/vil-file'
import type { DeviceInfo, VilFile, KeyboardDefinition } from '../../shared/types/protocol'
import type { SyncScope, SyncOperationResult } from '../../shared/types/sync'
import type { PipetteFileKeyboard, PipetteFileEntry } from '../app-types'
import type { ReloadResult } from './keyboard-types'
import { useLatestRequest } from './use-latest-request'
import { affectsStoredKeyboards, useSyncUnitApplied } from './use-sync-unit-applied'

interface Options {
  // Device connection
  connectDevice: (dev: DeviceInfo) => Promise<boolean>
  disconnectDevice: () => Promise<void>
  connectDummy: () => void
  connectPipetteFile: (name: string) => void
  isPipetteFile: boolean
  // Keyboard
  keyboardUid: string | undefined
  keyboardReload: () => Promise<ReloadResult>
  keyboardReset: () => void
  keyboardLoadDummy: (def: KeyboardDefinition) => void
  keyboardLoadPipetteFile: (vil: VilFile) => void
  refreshUnlockStatus: () => Promise<void>
  unlocked: boolean
  activityCount: number
  // Device prefs
  applyDevicePrefs: (uid: string) => Promise<void>
  saveWaitingPrefs: (uid: string) => Promise<void>
  autoLockTime: number
  // Sync
  autoSync: boolean
  authenticated: boolean
  hasPassword: boolean
  syncNow: (direction: 'download' | 'upload', scope?: SyncScope) => Promise<SyncOperationResult>
  deviceSyncing: boolean
  // First-sync auto-fire (i18n/theme packs on Drive arrive at the first
  // connect instead of at the next poll pass). `packsPulledOnce` is read
  // from AppConfig; `markPacksPulledOnce`
  // persists it back — called only after a successful pull, so a
  // failure retries on the next connect.
  packsPulledOnce: boolean
  markPacksPulledOnce: () => void
  // Cross-cutting callbacks
  resetUIState: () => void
  clearFileStatus: () => void
  resetHubState: () => void
  matrixMode: boolean
  typingTestMode: boolean
  typingTestViewOnly: boolean
  // REC armed means the user intends to record keystrokes on the plain
  // editor. If auto-lock fired mid-recording, the unlock gate would
  // immediately re-prompt for unlock, producing a lock/unlock loop.
  typingRecordEnabled: boolean
  // Last-device persistence (restoreLastSession). Called on a genuine
  // real-device connect success / user-initiated disconnect only — the
  // dummy and pipette-file paths never call handleConnect/handleDisconnect
  // with a real device, so they never touch this.
  saveLastDevice: (device: DeviceInfo) => void
  clearLastDevice: () => void
}

export function useDeviceLifecycle(options: Options) {
  const {
    connectDevice,
    disconnectDevice,
    connectDummy,
    connectPipetteFile,
    isPipetteFile,
    keyboardUid,
    keyboardReload,
    keyboardReset,
    keyboardLoadDummy,
    keyboardLoadPipetteFile,
    refreshUnlockStatus,
    unlocked,
    activityCount,
    applyDevicePrefs,
    saveWaitingPrefs,
    autoLockTime,
    autoSync,
    authenticated,
    hasPassword,
    syncNow,
    deviceSyncing,
    packsPulledOnce,
    markPacksPulledOnce,
    resetUIState,
    clearFileStatus,
    resetHubState,
    matrixMode,
    typingTestMode,
    typingTestViewOnly,
    typingRecordEnabled,
    saveLastDevice,
    clearLastDevice,
  } = options

  const { t } = useTranslation()

  const [fileLoadError, setFileLoadError] = useState<string | null>(null)
  const [deviceLoadError, setDeviceLoadError] = useState<string | null>(null)
  const [showSettings, setShowSettings] = useState(false)
  const [showDataModal, setShowDataModal] = useState(false)
  const [lastLoadedLabel, setLastLoadedLabel] = useState('')
  const [pipetteFileKeyboards, setPipetteFileKeyboards] = useState<PipetteFileKeyboard[]>([])
  const [pipetteFileEntries, setPipetteFileEntries] = useState<PipetteFileEntry[]>([])
  const pipetteFileSavedActivityRef = useRef(0)
  const hasFavSyncedForDataRef = useRef(false)

  // Clear loaded label when device identity changes
  useEffect(() => {
    if (!isPipetteFile) setLastLoadedLabel('')
  }, [keyboardUid, isPipetteFile])

  // Counts what was opened or closed, so a connect that was left applies
  // no preferences.
  const sessionRef = useRef(0)

  const handleDisconnect = useCallback(async (opts?: { keepLastDevice?: boolean }) => {
    sessionRef.current++
    try {
      await window.vialAPI.lock().catch(() => {})
      await disconnectDevice()
    } finally {
      keyboardReset()
      resetUIState()
      clearFileStatus()
      setLastLoadedLabel('')
      setDeviceLoadError(null)
      resetHubState()
      // Only a user-intended disconnect forgets the remembered device;
      // internal cleanup disconnects (the not-Vial-compatible bailout in
      // handleConnect) keep it, so a transient reload failure can't
      // silently disable restoreLastSession.
      if (!opts?.keepLastDevice) clearLastDevice()
    }
  }, [disconnectDevice, keyboardReset, resetUIState, clearFileStatus, resetHubState, clearLastDevice])

  const handleConnect = useCallback(
    async (dev: DeviceInfo) => {
      const session = ++sessionRef.current
      setFileLoadError(null)
      setDeviceLoadError(null)
      const success = await connectDevice(dev)
      if (success) {
        const reloadResult = await keyboardReload()
        if (reloadResult.ok) {
          const uid = reloadResult.uid
          // Name the keyboard from its USB product name on connect, so a board
          // that never saves a keymap still shows a name instead of its uid.
          // Fire-and-forget; the handler no-ops when a name already exists.
          void window.vialAPI.keyboardMetaNameIfMissing(uid, dev.productName).catch(() => { /* best-effort */ })
          // Record this as the last-connected device for restoreLastSession,
          // once we know the connect is genuine (uid resolved, not a
          // "not Vial compatible" bailout below).
          saveLastDevice(dev)
          // Pull the cloud copies of keyboards/{uid}/* (and favorites) BEFORE
          // applying local prefs, so prefs reflect the cloud copy when it
          // lands in time. A missing local file never writes defaults, so a
          // busy or failed download only means in-memory defaults are shown
          // until prefs are applied again.
          // Covers favorites too because syncNow has a global `isSyncing`
          // mutex — running the two scopes here as one call avoids a race
          // with useDeviceAutoSync's parallel `syncNow` no-oping silently.
          if (autoSync && authenticated && hasPassword) {
            try {
              await syncNow('download', { favorites: true, keyboard: uid })
            } catch {
              // Non-fatal — fall through to apply whatever local data we have.
            }
            // First-sync auto-fire: a once-only 'packs' pull (i18n +
            // theme packs), sequenced strictly after the favorites +
            // keyboard sync above so it never delays or races it.
            // Error-tolerant like the sync above — failure leaves
            // packsPulledOnce false so the next connect retries. Gated on
            // status === 'completed' (not just "didn't throw" — syncNow
            // never throws for a busy race or missing credentials, it
            // just returns status: 'skipped'/'partial'): a race with
            // useDeviceAutoSync's own parallel syncNow call, or a
            // sync-unit failure mid-pass, must also retry next connect
            // rather than being marked done on a no-op or partial pull.
            if (!packsPulledOnce) {
              try {
                const result = await syncNow('download', 'packs')
                if (result.status === 'completed') markPacksPulledOnce()
              } catch {
                // Non-fatal — retried on the next connect.
              }
            }
          }
          // Another keyboard, a dummy, a file or nothing may be open by
          // now: these preferences are not for it, but what was changed on
          // this one is still saved.
          if (session === sessionRef.current) await applyDevicePrefs(uid)
          else await saveWaitingPrefs(uid)
        } else if (reloadResult.reason !== 'cancelled') {
          try { await handleDisconnect({ keepLastDevice: true }) } catch { /* cleanup best-effort */ }
          setDeviceLoadError(
            t(reloadResult.reason === 'notVial' ? 'error.notVialCompatible' : 'error.deviceLoadFailed'),
          )
        }
      }
    },
    [connectDevice, keyboardReload, applyDevicePrefs, saveWaitingPrefs, handleDisconnect, t,
     autoSync, authenticated, hasPassword, syncNow, saveLastDevice,
     packsPulledOnce, markPacksPulledOnce],
  )

  // Locking while REC (typingRecordEnabled) is armed re-triggers the
  // REC-unlock gate and reopens the non-cancelable UnlockDialog, so any
  // caller that can run while REC is armed must disarm it first — auto-lock
  // below suspends on the flag, and the Security row's manual Lock goes
  // through a confirm that disarms REC before calling this (see
  // KeycodesOverlayPanel). A new Lock entry point must do the same.
  const handleLock = useCallback(async () => {
    await window.vialAPI.lock()
    await refreshUnlockStatus()
  }, [refreshUnlockStatus])

  useAutoLock({
    unlocked,
    autoLockMinutes: autoLockTime,
    activityCounter: activityCount,
    suspended: matrixMode || typingTestMode || typingTestViewOnly || typingRecordEnabled,
    onLock: handleLock,
  })

  const handleOpenDataModal = useCallback(() => {
    setShowDataModal(true)
    if (!hasFavSyncedForDataRef.current &&
        autoSync && authenticated && hasPassword && !deviceSyncing) {
      hasFavSyncedForDataRef.current = true
      void syncNow('download', 'favorites').catch(() => { hasFavSyncedForDataRef.current = false })
    }
  }, [autoSync, authenticated, hasPassword, syncNow, deviceSyncing])

  // Set once the saved-file browser has asked for entries; until then a sync
  // merge has nothing on screen to refresh.
  const pipetteFileEntriesLoadedRef = useRef(false)
  const beginFileEntriesRequest = useLatestRequest()

  const refreshPipetteFileEntries = useCallback(async () => {
    pipetteFileEntriesLoadedRef.current = true
    const isCurrent = beginFileEntriesRequest()
    try {
      const keyboards = await window.vialAPI.listStoredKeyboards()
      const kbList: PipetteFileKeyboard[] = []
      const entries: PipetteFileEntry[] = []
      for (const kb of keyboards) {
        const result = await window.vialAPI.snapshotStoreList(kb.uid)
        if (!result.success || !result.entries) continue
        let count = 0
        for (const e of result.entries) {
          if (e.vilVersion == null || e.vilVersion >= VILFILE_CURRENT_VERSION) {
            entries.push({
              uid: kb.uid,
              entryId: e.id,
              label: e.label,
              keyboardName: kb.name,
              savedAt: e.updatedAt ?? e.savedAt,
            })
            count++
          }
        }
        if (count > 0) {
          kbList.push({ uid: kb.uid, name: kb.name, entryCount: count })
        }
      }
      entries.sort((a, b) => b.savedAt.localeCompare(a.savedAt))
      if (!isCurrent()) return
      setPipetteFileKeyboards(kbList)
      setPipetteFileEntries(entries)
    } catch {
      // Non-critical
    }
  }, [beginFileEntriesRequest])

  useSyncUnitApplied(affectsStoredKeyboards, () => {
    if (pipetteFileEntriesLoadedRef.current) void refreshPipetteFileEntries()
  })

  const handleLoadDummy = useCallback(async () => {
    setFileLoadError(null)
    try {
      const result = await window.vialAPI.sideloadJson(t('app.loadDummy'))
      if (!result.success) {
        if (result.error !== 'cancelled') setFileLoadError(t('error.sideloadFailed'))
        return
      }
      if (!isKeyboardDefinition(result.data)) {
        setFileLoadError(t('error.sideloadInvalidDefinition'))
        return
      }
      sessionRef.current++
      connectDummy()
      keyboardLoadDummy(result.data)
    } catch {
      setFileLoadError(t('error.sideloadFailed'))
    }
  }, [connectDummy, keyboardLoadDummy, t])

  const openPipetteVil = useCallback(async (vil: VilFile, fallbackName: string, loadedLabel?: string) => {
    const name = vil.definition?.name ?? fallbackName
    sessionRef.current++
    connectPipetteFile(name)
    keyboardLoadPipetteFile(vil)
    pipetteFileSavedActivityRef.current = activityCount
    setLastLoadedLabel(loadedLabel ?? '')
    if (vil.uid) {
      await applyDevicePrefs(vil.uid)
    }
  }, [connectPipetteFile, keyboardLoadPipetteFile, activityCount, applyDevicePrefs])

  const handleOpenPipetteFileEntry = useCallback(async (entry: PipetteFileEntry) => {
    setFileLoadError(null)
    try {
      const result = await window.vialAPI.snapshotStoreLoad(entry.uid, entry.entryId)
      if (!result.success || !result.data) {
        setFileLoadError(t('error.loadFailed'))
        return
      }
      const parsed: unknown = JSON.parse(result.data)
      if (!isVilFile(parsed) || isVilFileV1(parsed)) {
        setFileLoadError(t('error.vilV1NotSupported'))
        return
      }
      await openPipetteVil(parsed, entry.keyboardName, entry.label || entry.keyboardName)
    } catch {
      setFileLoadError(t('error.loadFailed'))
    }
  }, [openPipetteVil, t])

  const handleLoadPipetteFile = useCallback(async () => {
    setFileLoadError(null)
    try {
      const result = await window.vialAPI.loadLayout(t('app.loadPipetteFile'), ['pipette'])
      if (!result.success) {
        if (result.error !== 'cancelled') setFileLoadError(t('error.loadFailed'))
        return
      }
      if (!result.data) {
        setFileLoadError(t('error.loadFailed'))
        return
      }
      const parsed: unknown = JSON.parse(result.data)
      if (!isVilFile(parsed) || isVilFileV1(parsed)) {
        setFileLoadError(t('error.vilV1NotSupported'))
        return
      }
      const fileName = result.filePath?.split('/').pop()?.split('\\').pop()?.replace(/\.[^.]+$/, '') ?? ''
      await openPipetteVil(parsed, 'Keyboard', fileName)
    } catch {
      setFileLoadError(t('error.loadFailed'))
    }
  }, [openPipetteVil, t])

  const clearFileLoadError = useCallback(() => setFileLoadError(null), [])

  return {
    fileLoadError,
    clearFileLoadError,
    deviceLoadError,
    showSettings,
    setShowSettings,
    showDataModal,
    setShowDataModal,
    lastLoadedLabel,
    setLastLoadedLabel,
    pipetteFileKeyboards,
    pipetteFileEntries,
    pipetteFileSavedActivityRef,
    handleConnect,
    handleDisconnect,
    handleLock,
    handleOpenDataModal,
    refreshPipetteFileEntries,
    handleLoadDummy,
    handleLoadPipetteFile,
    handleOpenPipetteFileEntry,
  }
}
