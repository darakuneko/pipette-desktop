// SPDX-License-Identifier: GPL-2.0-or-later

import { useCallback, useState } from 'react'
import { useTranslation } from 'react-i18next'
import type { KeyboardDefinition, VilFile } from '../../shared/types/protocol'
import type { SnapshotMeta } from '../../shared/types/snapshot-store'
import { isVilFile, isVilFileV1, migrateVilFileToV2 } from '../../shared/vil-file'
import { applyVilErrorKey, type ApplyVilResult } from './keyboard-types'
import { useLatestRequest } from './use-latest-request'
import { useSyncUnitApplied } from './use-sync-unit-applied'

export interface UseLayoutStoreOptions {
  deviceUid: string
  deviceName: string
  serialize: () => VilFile
  applyVilFile: (vil: VilFile) => Promise<ApplyVilResult>
  /** Current device definition — used for v1→v2 auto-migration */
  currentDefinition: KeyboardDefinition | null
}

export function useLayoutStore({
  deviceUid,
  deviceName,
  serialize,
  applyVilFile,
  currentDefinition,
}: UseLayoutStoreOptions) {
  const { t } = useTranslation()
  const [entries, setEntries] = useState<SnapshotMeta[]>([])
  const [error, setError] = useState<string | null>(null)
  const [saving, setSaving] = useState(false)
  const [loading, setLoading] = useState(false)

  const beginListRequest = useLatestRequest(deviceUid)

  const refreshEntries = useCallback(async () => {
    const isCurrent = beginListRequest()
    try {
      const result = await window.vialAPI.snapshotStoreList(deviceUid)
      if (isCurrent() && result.success && result.entries) {
        setEntries(result.entries)
      }
    } catch {
      // Silently ignore list errors
    }
  }, [deviceUid, beginListRequest])

  useSyncUnitApplied(
    (unit) => unit === `keyboards/${deviceUid}/snapshots`,
    () => { void refreshEntries() },
  )

  /** Serializes the keymap, hands it to `store` and re-reads the list.
   *  Answers the new entry, or null with `error` set. */
  const storeKeymap = useCallback(async (
    store: (json: string, vilVersion?: number) => ReturnType<typeof window.vialAPI.snapshotStoreSave>,
  ): Promise<SnapshotMeta | null> => {
    setError(null)
    setSaving(true)
    try {
      const vilFile = serialize()
      const json = JSON.stringify(vilFile, null, 2)
      const result = await store(json, vilFile.version)
      if (!result.success) {
        setError(result.error === 'max entries reached' ? t('layoutStore.maxEntriesReached') : t('layoutStore.saveFailed'))
        return null
      }
      await refreshEntries()
      return result.entry ?? null
    } catch {
      setError(t('layoutStore.saveFailed'))
      return null
    } finally {
      setSaving(false)
    }
  }, [serialize, refreshEntries, t])

  const saveLayout = useCallback(async (label: string): Promise<string | null> => {
    const entry = await storeKeymap((json, vilVersion) =>
      window.vialAPI.snapshotStoreSave(deviceUid, json, deviceName, label, vilVersion))
    return entry?.id ?? null
  }, [deviceUid, deviceName, storeKeymap])

  /** Saves the keymap in place of `entryId` in one store write, so a failed
   *  save keeps that entry. The new entry keeps the Hub link of the old one;
   *  `hubPostId` is linked only when that one has none. */
  const replaceLayout = useCallback(
    (entryId: string, label: string, hubPostId?: string) =>
      storeKeymap((json, vilVersion) =>
        window.vialAPI.snapshotStoreReplace(deviceUid, entryId, json, deviceName, label, vilVersion, hubPostId)),
    [deviceUid, deviceName, storeKeymap],
  )

  const loadLayout = useCallback(async (entryId: string): Promise<boolean> => {
    setError(null)
    setLoading(true)
    try {
      const result = await window.vialAPI.snapshotStoreLoad(deviceUid, entryId)
      if (!result.success || !result.data) {
        setError(t('layoutStore.loadFailed'))
        return false
      }

      const parsed: unknown = JSON.parse(result.data)
      if (!isVilFile(parsed)) {
        setError(t('layoutStore.loadFailed'))
        return false
      }

      let toApply: VilFile = parsed
      let upgradedJson: string | null = null
      // Auto-migrate v1 → v2: embed current device definition + protocol metadata
      if (isVilFileV1(parsed) && currentDefinition) {
        const current = serialize()
        const migrated = migrateVilFileToV2(parsed, {
          definition: currentDefinition,
          viaProtocol: current.viaProtocol,
          vialProtocol: current.vialProtocol,
          featureFlags: current.featureFlags,
        })
        upgradedJson = JSON.stringify(migrated, null, 2)
        toApply = migrated
      }

      const r = await applyVilFile(toApply)
      if (!r.ok) {
        setError(t(applyVilErrorKey(r)))
        return false
      }
      if (upgradedJson !== null) {
        // Rewritten only now that the load applied, and not as a save of the
        // user's: `migrateFrom` keeps a delete or a newer edit, here or on
        // another computer. Not awaited, so it does not hold up the load.
        window.vialAPI.snapshotStoreUpdate(
          deviceUid,
          entryId,
          upgradedJson,
          toApply.version,
          { migrateFrom: result.data },
        ).then((r) => { if (!r.success) console.warn('[Snapshot] v1→v2 migration failed:', r.error) })
      }
      return true
    } catch {
      setError(t('layoutStore.loadFailed'))
      return false
    } finally {
      setLoading(false)
    }
  }, [deviceUid, applyVilFile, currentDefinition, t])

  const renameEntry = useCallback(async (entryId: string, newLabel: string): Promise<boolean> => {
    setError(null)
    try {
      const result = await window.vialAPI.snapshotStoreRename(deviceUid, entryId, newLabel)
      if (!result.success) {
        return false
      }
      await refreshEntries()
      return true
    } catch {
      return false
    }
  }, [deviceUid, refreshEntries])

  const deleteEntry = useCallback(async (entryId: string): Promise<boolean> => {
    setError(null)
    try {
      const result = await window.vialAPI.snapshotStoreDelete(deviceUid, entryId)
      if (!result.success) {
        return false
      }
      await refreshEntries()
      return true
    } catch {
      return false
    }
  }, [deviceUid, refreshEntries])

  const clearError = useCallback(() => setError(null), [])

  return {
    entries,
    error,
    saving,
    loading,
    refreshEntries,
    saveLayout,
    replaceLayout,
    loadLayout,
    renameEntry,
    deleteEntry,
    clearError,
  }
}
