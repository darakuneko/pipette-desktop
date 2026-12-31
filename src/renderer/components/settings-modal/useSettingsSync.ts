// SPDX-License-Identifier: GPL-2.0-or-later

import { useState, useCallback, useRef, useEffect } from 'react'
import { useTranslation } from 'react-i18next'
import { SyncAuthStartError, type UseSyncReturn } from '../../hooks/useSync'
import type { AppNotification } from '../../../shared/types/notification'
import type { ModalTabId } from '../editors/modal-tabs'
import type { PasswordMode } from './settings-modal-shared'
import { syncCredentialI18nKey, type LastSyncResult, type SyncProgress } from '../../../shared/types/sync'

const PASSWORD_MISMATCH_KEY = 'sync.passwordMismatch'

/** The mismatch reports a successful password save has already answered.
 *  Compared by object identity: useSync builds a new object per event. */
interface ResolvedMismatch {
  lastSyncResult: LastSyncResult | null
  progress: SyncProgress | null
}

export interface UseSettingsSyncOptions {
  sync: UseSyncReturn
  connectedKeyboardUid?: string
  hubEnabled: boolean
  onHubEnabledChange: (enabled: boolean) => void
  activeTab: ModalTabId
}

export function useSettingsSync({
  sync,
  connectedKeyboardUid,
  hubEnabled,
  onHubEnabledChange,
  activeTab,
}: UseSettingsSyncOptions) {
  const { t } = useTranslation()

  const [password, setPassword] = useState('')
  const [passwordScore, setPasswordScore] = useState<number | null>(null)
  const [passwordFeedback, setPasswordFeedback] = useState<string[]>([])
  const [passwordError, setPasswordError] = useState<string | null>(null)
  const [passwordMode, setPasswordMode] = useState<PasswordMode>('idle')
  // Change Password stopped because the stored password no longer matches.
  const [changeMismatch, setChangeMismatch] = useState(false)
  const [resolvedMismatch, setResolvedMismatch] = useState<ResolvedMismatch>({ lastSyncResult: null, progress: null })
  const [busy, setBusy] = useState(false)
  const [authenticating, setAuthenticating] = useState(false)
  const [authError, setAuthError] = useState<string | null>(null)
  const [signOutError, setSignOutError] = useState<string | null>(null)
  const [confirmingGoogleDisconnect, setConfirmingGoogleDisconnect] = useState(false)
  const [confirmingHubDisconnect, setConfirmingHubDisconnect] = useState(false)
  const [recentNotifications, setRecentNotifications] = useState<AppNotification[]>([])
  const [notificationLoading, setNotificationLoading] = useState(false)
  const notificationFetchedRef = useRef(false)
  const authInFlight = useRef(false)
  const validationSeq = useRef(0)
  // Read after an await, so the save answers the mismatch reports of that moment.
  const syncRef = useRef(sync)

  useEffect(() => {
    syncRef.current = sync
  }, [sync])

  useEffect(() => {
    if (activeTab !== 'notification' || notificationFetchedRef.current) return

    let cancelled = false
    setNotificationLoading(true)
    window.vialAPI.notificationFetch().then((result) => {
      if (cancelled) return
      if (result.success && result.notifications) {
        const sorted = [...result.notifications]
          .sort((a, b) => new Date(b.publishedAt).getTime() - new Date(a.publishedAt).getTime())
          .slice(0, 3)
        setRecentNotifications(sorted)
      }
    }).catch(() => {
      // Network errors are non-critical
    }).finally(() => {
      if (cancelled) return
      notificationFetchedRef.current = true
      setNotificationLoading(false)
    })
    return () => { cancelled = true }
  }, [activeTab])

  useEffect(() => {
    setConfirmingGoogleDisconnect(false)
    setSignOutError(null)
  }, [sync.authStatus.authenticated])
  useEffect(() => { setConfirmingHubDisconnect(false) }, [hubEnabled])

  const handleSignIn = useCallback(async () => {
    if (authInFlight.current) return
    authInFlight.current = true
    setAuthenticating(true)
    setAuthError(null)
    try {
      await sync.startAuth()
    } catch (err) {
      if (err instanceof SyncAuthStartError && err.reason === 'syncBusy') {
        setAuthError(t('sync.signInBusy'))
      } else {
        const detail = err instanceof Error ? err.message : ''
        setAuthError(detail || t('sync.authFailed'))
      }
    } finally {
      authInFlight.current = false
      setAuthenticating(false)
    }
  }, [sync, t])

  // Hub stays connected when the sign-out is refused (e.g. during a
  // password change): the account is still signed in.
  const handleGoogleDisconnect = useCallback(async () => {
    setConfirmingGoogleDisconnect(false)
    setSignOutError(null)
    const result = await sync.signOut()
    if (result.success) {
      onHubEnabledChange(false)
    } else if (result.reason === 'syncBusy') {
      // Another sign-in or sign-out is switching tokens; the main process
      // message for it is not an i18n key.
      setSignOutError(t('sync.signOutBusy'))
    } else {
      const error = result.error ?? 'sync.authFailed'
      setSignOutError(t(error, error))
    }
  }, [sync, onHubEnabledChange, t])

  const handleHubDisconnect = useCallback(() => {
    onHubEnabledChange(false)
    setConfirmingHubDisconnect(false)
  }, [onHubEnabledChange])

  const handlePasswordChange = useCallback(
    async (value: string) => {
      setPassword(value)
      setPasswordError(null)
      setPasswordScore(null)
      setPasswordFeedback([])
      if (value.length > 0) {
        const seq = ++validationSeq.current
        const result = await sync.validatePassword(value)
        if (seq !== validationSeq.current) return
        setPasswordScore(result.score)
        setPasswordFeedback(result.feedback)
      } else {
        validationSeq.current++
      }
    },
    [sync],
  )

  // The typed password and its rating; a save's failure stays.
  const dropTypedPassword = useCallback(() => {
    // A rating still on its way is of the dropped text.
    validationSeq.current++
    setPassword('')
    setPasswordScore(null)
    setPasswordFeedback([])
  }, [])

  const clearPasswordForm = useCallback(() => {
    dropTypedPassword()
    setPasswordError(null)
    setPasswordMode('idle')
  }, [dropTypedPassword])

  // The stored password's row, or the keychain notice, takes the field's
  // place: what was typed does not stay in a field out of sight.
  const fieldReplaced = sync.hasPassword || sync.passwordStatus === 'keystoreUnavailable'
  useEffect(() => {
    if (fieldReplaced && passwordMode === 'idle' && !busy) dropTypedPassword()
  }, [fieldReplaced, passwordMode, busy, dropTypedPassword])

  const startChangePassword = useCallback(() => {
    clearPasswordForm()
    setPasswordMode('change')
  }, [clearPasswordForm])

  const startReenterPassword = useCallback(() => {
    clearPasswordForm()
    setPasswordMode('reenter')
  }, [clearPasswordForm])

  const handleSyncNow = useCallback(async () => {
    setBusy(true)
    try {
      await sync.syncNow('download', 'favorites')
      if (connectedKeyboardUid) {
        await sync.syncNow('download', { keyboard: connectedKeyboardUid })
      }
      await sync.syncNow('upload', 'favorites')
      if (connectedKeyboardUid) {
        await sync.syncNow('upload', { keyboard: connectedKeyboardUid })
      }
    } finally {
      setBusy(false)
    }
  }, [sync, connectedKeyboardUid])

  const handleSetPassword = useCallback(async () => {
    if (passwordMode !== 'reenter' && (passwordScore === null || passwordScore < 4)) {
      setPasswordError(t('sync.passwordTooWeak'))
      return
    }
    const save = {
      idle: sync.setPassword,
      change: sync.changePassword,
      reenter: sync.replacePassword,
    }[passwordMode]
    let resync = false
    setBusy(true)
    try {
      const result = await save(password)
      if (result.success) {
        // A saved password matches Google Drive, so every mismatch reported
        // so far is answered; only a later one shows the warning again.
        setResolvedMismatch({ lastSyncResult: syncRef.current.lastSyncResult, progress: syncRef.current.progress })
        setChangeMismatch(false)
        clearPasswordForm()
        resync = passwordMode === 'reenter'
      } else {
        if (passwordMode === 'change' && result.error === PASSWORD_MISMATCH_KEY) setChangeMismatch(true)
        // 'syncBusy' only comes from a sign-in or sign-out.
        const errorKey = result.reason && result.reason !== 'syncBusy'
          ? syncCredentialI18nKey('changePasswordError', result.reason)
          : (result.error ?? 'sync.passwordSetFailed')
        setPasswordError(t(errorKey, errorKey))
      }
    } finally {
      setBusy(false)
    }
    // Started once the form is closed; the sync status shows its progress.
    if (resync) void handleSyncNow()
  }, [sync, password, passwordScore, passwordMode, clearPasswordForm, handleSyncNow, t])

  const passwordMismatch = sync.hasPassword && (
    changeMismatch
    || (sync.lastSyncResult?.message === PASSWORD_MISMATCH_KEY && sync.lastSyncResult !== resolvedMismatch.lastSyncResult)
    || (sync.progress?.message === PASSWORD_MISMATCH_KEY && sync.progress !== resolvedMismatch.progress)
  )

  const handleAutoSyncToggle = useCallback(async () => {
    const newValue = !sync.config.autoSync
    sync.setConfig({ autoSync: newValue })
    if (newValue && sync.authStatus.authenticated && sync.hasPassword) {
      await handleSyncNow()
    }
  }, [sync, handleSyncNow])

  const syncDisabled = busy || !sync.authStatus.authenticated || !sync.hasPassword || sync.syncStatus === 'syncing' || sync.syncUnavailable

  return {
    password,
    passwordScore,
    passwordFeedback,
    passwordError,
    passwordMode,
    startChangePassword,
    startReenterPassword,
    passwordMismatch,
    busy,
    authenticating,
    authError,
    signOutError,
    confirmingGoogleDisconnect,
    setConfirmingGoogleDisconnect,
    confirmingHubDisconnect,
    setConfirmingHubDisconnect,
    syncDisabled,
    handleSignIn,
    handleGoogleDisconnect,
    handleHubDisconnect,
    handlePasswordChange,
    clearPasswordForm,
    handleSetPassword,
    handleSyncNow,
    handleAutoSyncToggle,
    recentNotifications,
    notificationLoading,
  }
}
