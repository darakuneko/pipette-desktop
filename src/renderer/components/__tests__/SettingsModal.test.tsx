// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { describe, it, expect, vi, beforeEach, afterEach, type Mock } from 'vitest'
import { clearMocks } from '@tauri-apps/api/mocks'
import { render, screen, fireEvent, waitFor, act } from '@testing-library/react'
import { SettingsModal } from '../SettingsModal'
import { SyncAuthStartError, type UseSyncReturn } from '../../hooks/useSync'
import { HUB_ERROR_DISPLAY_NAME_CONFLICT } from '../../../shared/types/hub'
import type { NotificationFetchResult } from '../../../shared/types/notification'
import { DEFAULT_APP_CONFIG, type SyncOperationResult } from '../../../shared/types/sync'
import { notificationBackends } from '../../hooks/__tests__/notification-backends'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string) => key,
  }),
}))

vi.mock('../../i18n', () => ({
  default: { changeLanguage: vi.fn() },
  SUPPORTED_LANGUAGES: [
    { id: 'builtin:en', name: 'English' },
  ],
}))

const mockAppConfigSet = vi.fn()
// Mutable so individual tests can set trayResident/startInTray before
// rendering (e.g. to exercise the startInTray disabled-dependency and
// the trayResident-off-clears-startInTray behavior).
const mockAppConfigState: Record<string, unknown> = { language: 'en' }
vi.mock('../../hooks/useAppConfig', () => ({
  useAppConfig: () => ({
    config: mockAppConfigState,
    loading: false,
    set: mockAppConfigSet,
  }),
}))

vi.mock('../../../../src-tauri/crates/pipette-ui/assets/app-icon.png', () => ({ default: 'test-app-icon.png' }))

// Stub useKeyLabels so the layout dropdown surfaces the legacy ids
// synchronously — the layout-change test still selects 'dvorak'.
vi.mock('../../hooks/useKeyLabels', () => ({
  useKeyLabels: () => ({
    metas: [
      { id: 'dvorak', name: 'Dvorak', uploaderName: 'pipette', filename: '', savedAt: '', updatedAt: '' },
      { id: 'colemak', name: 'Colemak', uploaderName: 'pipette', filename: '', savedAt: '', updatedAt: '' },
      { id: 'japanese', name: 'Japanese (QWERTY)', uploaderName: 'pipette', filename: '', savedAt: '', updatedAt: '' },
    ],
    loading: false,
    error: null,
    refresh: async () => {},
    holdChangeRefresh: () => {},
    importFromFile: async () => ({ success: true }),
    exportEntry: async () => ({ success: true }),
    reorder: async () => ({ success: true }),
    rename: async () => ({ success: true }),
    remove: async () => ({ success: true }),
    hubSearch: async () => ({ success: true, data: { items: [], total: 0, page: 1, per_page: 20 } }),
    hubDownload: async () => ({ success: true }),
    hubUpload: async () => ({ success: true }),
    hubUpdate: async () => ({ success: true }),
    hubDelete: async () => ({ success: true }),
  }),
}))

vi.mock('../editors/ModalCloseButton', () => ({
  ModalCloseButton: ({ testid, onClick }: { testid: string; onClick: () => void }) => (
    <button data-testid={testid} onClick={onClick}>close</button>
  ),
}))

const mockOpenExternal = vi.fn().mockResolvedValue(undefined)
const mockNotificationFetch = vi.fn().mockResolvedValue({ success: true, notifications: [] })
// `useKeyLabels` (used by SettingsToolsTab to populate the layout
// dropdown) calls `keyLabelStoreList` on mount. Stub it so the dropdown
// can offer the legacy ids the layout-change test still selects.
const KEY_LABEL_LIST_STUB = [
  { id: 'dvorak', name: 'Dvorak', uploaderName: 'pipette', filename: '', savedAt: '', updatedAt: '' },
  { id: 'colemak', name: 'Colemak', uploaderName: 'pipette', filename: '', savedAt: '', updatedAt: '' },
  { id: 'japanese', name: 'Japanese (QWERTY)', uploaderName: 'pipette', filename: '', savedAt: '', updatedAt: '' },
]
const mockPasswordChangeStatus = vi.fn()
const mockPasswordChangeLockStatus = vi.fn()
const mockPasswordChangeResume = vi.fn()
const mockPasswordChangeReleaseLocks = vi.fn()
const mockSyncFormatStatus = vi.fn().mockResolvedValue(null)
const mockAppConfigLogDir = vi.fn()
const mockMcpStatus = vi.fn()
const BASE_VIAL_API = {
  syncFormatStatus: mockSyncFormatStatus,
  syncOnFormatStatusChanged: () => () => {},
  syncPasswordChangeStatus: mockPasswordChangeStatus,
  syncPasswordChangeLockStatus: mockPasswordChangeLockStatus,
  syncPasswordChangeResume: mockPasswordChangeResume,
  syncPasswordChangeReleaseLocks: mockPasswordChangeReleaseLocks,
  openExternal: mockOpenExternal,
  notificationFetch: mockNotificationFetch,
  keyLabelStoreList: async () => ({ success: true, data: KEY_LABEL_LIST_STUB }),
  keyLabelStoreGet: async () => ({ success: false, errorCode: 'NOT_FOUND' }),
  appConfigLogDir: mockAppConfigLogDir,
  mcpStatus: mockMcpStatus,
}
function installBaseVialAPI(): void {
  Object.defineProperty(window, 'vialAPI', { value: BASE_VIAL_API, writable: true, configurable: true })
}
installBaseVialAPI()

const FULLY_CONFIGURED: Partial<UseSyncReturn> = {
  authStatus: { authenticated: true },
  hasPassword: true,
  config: { ...DEFAULT_APP_CONFIG, autoSync: false },
}

const SYNC_ENABLED: Partial<UseSyncReturn> = {
  ...FULLY_CONFIGURED,
  config: { ...DEFAULT_APP_CONFIG, autoSync: true },
}

function makeSyncMock(overrides?: Partial<UseSyncReturn>): UseSyncReturn {
  return {
    config: { ...DEFAULT_APP_CONFIG },
    authStatus: { authenticated: false },
    // Follows `hasPassword` unless a test sets it, as useSync derives one from the other.
    passwordStatus: overrides?.hasPassword ? 'readable' : 'noPasswordFile',
    hasPassword: false,
    hasPendingChanges: false,
    progress: null,
    lastSyncResult: null,
    syncStatus: 'none',
    loading: false,
    hasRemotePassword: null,
    checkingRemotePassword: false,
    syncUnavailable: false,
    syncReadinessReason: null,
    retryRemoteCheck: vi.fn(),
    startAuth: vi.fn().mockResolvedValue(undefined),
    signOut: vi.fn().mockResolvedValue({ success: true }),
    setConfig: vi.fn().mockResolvedValue(undefined),
    setPassword: vi.fn().mockResolvedValue({ success: true }),
    changePassword: vi.fn().mockResolvedValue({ success: true }),
    replacePassword: vi.fn().mockResolvedValue({ success: true }),
    resetSyncTargets: vi.fn().mockResolvedValue({ success: true }),
    validatePassword: vi.fn().mockResolvedValue({ score: 4, feedback: [] }),
    syncNow: vi.fn().mockResolvedValue({ success: true, status: 'completed' }),
    refreshStatus: vi.fn().mockResolvedValue(undefined),
    resetAfterAppSettings: vi.fn().mockResolvedValue(undefined),
    refreshPasswordStatus: vi.fn().mockResolvedValue(undefined),
    deleteFiles: vi.fn().mockResolvedValue({ success: true }),
    listTrash: vi.fn().mockResolvedValue({ success: true, files: [] }),
    restoreTrash: vi.fn().mockResolvedValue({ success: true }),
    deleteTrash: vi.fn().mockResolvedValue({ success: true, deleted: [], skipped: [] }),
    ...overrides,
  }
}

const defaultProps = {
  theme: 'system' as const,
  onThemeChange: vi.fn(),
  defaultLayout: 'qwerty',
  onDefaultLayoutChange: vi.fn(),
  defaultAutoAdvance: true,
  onDefaultAutoAdvanceChange: vi.fn(),
  defaultLayerPanelOpen: false,
  onDefaultLayerPanelOpenChange: vi.fn(),
  defaultBasicViewType: 'ansi' as const,
  onDefaultBasicViewTypeChange: vi.fn(),
  defaultSplitKeyMode: 'split' as const,
  onDefaultSplitKeyModeChange: vi.fn(),
  defaultQuickSelect: false,
  onDefaultQuickSelectChange: vi.fn(),
  autoLockTime: 10 as const,
  onAutoLockTimeChange: vi.fn(),
  maxKeymapHistory: 10,
  onMaxKeymapHistoryChange: vi.fn(),
  hubEnabled: true,
  onHubEnabledChange: vi.fn(),
  hubAuthenticated: false,
  hubDisplayName: null,
  onHubDisplayNameChange: vi.fn().mockResolvedValue({ success: true }),
}

describe('SettingsModal', () => {
  let onClose: Mock<() => void>

  beforeEach(() => {
    vi.clearAllMocks()
    onClose = vi.fn()
    defaultProps.onThemeChange = vi.fn()
    defaultProps.onDefaultLayoutChange = vi.fn()
    defaultProps.onDefaultAutoAdvanceChange = vi.fn()
    defaultProps.onAutoLockTimeChange = vi.fn()
    defaultProps.onHubEnabledChange = vi.fn()
    defaultProps.hubAuthenticated = false
    for (const key of Object.keys(mockAppConfigState)) {
      if (key !== 'language') delete mockAppConfigState[key]
    }
    mockPasswordChangeStatus.mockReset()
    mockPasswordChangeStatus.mockResolvedValue({ kind: 'none' })
    mockAppConfigLogDir.mockReset()
    mockAppConfigLogDir.mockResolvedValue('/home/user/.config/pipette-desktop/logs')
    mockMcpStatus.mockReset()
    mockMcpStatus.mockResolvedValue({
      listening: true,
      error: null,
      clients: 1,
      endpoint: '/home/user/.config/pipette-desktop/mcp/pipette.sock',
      userData: '/home/user/.config/pipette-desktop',
      sidecarPath: '/usr/bin/pipette-mcp',
      canInstallSidecar: false,
      sidecarOutdated: false,
    })
    mockPasswordChangeLockStatus.mockReset()
    mockPasswordChangeLockStatus.mockResolvedValue(null)
    mockPasswordChangeResume.mockReset()
    mockPasswordChangeResume.mockResolvedValue({ success: true })
    mockPasswordChangeReleaseLocks.mockReset()
    mockPasswordChangeReleaseLocks.mockResolvedValue({ success: true })
  })

  function renderAndSwitchToTools(props?: Partial<Parameters<typeof SettingsModal>[0]>) {
    const result = render(<SettingsModal sync={makeSyncMock()} {...defaultProps} onClose={onClose} {...props} />)
    fireEvent.click(screen.getByTestId('settings-tab-tools'))
    return result
  }

  function renderAndSwitchToData(props?: Partial<Parameters<typeof SettingsModal>[0]>) {
    const result = render(<SettingsModal sync={makeSyncMock()} {...defaultProps} onClose={onClose} {...props} />)
    fireEvent.click(screen.getByTestId('settings-tab-data'))
    return result
  }

  it('renders sign-in button when not authenticated', () => {
    renderAndSwitchToData()

    expect(screen.getByTestId('sync-sign-in')).toBeInTheDocument()
    expect(screen.queryByTestId('sync-sign-out')).not.toBeInTheDocument()
  })

  it('renders connected status and sign-out when authenticated', () => {
    renderAndSwitchToData({ sync: makeSyncMock({ authStatus: { authenticated: true } }) })

    expect(screen.getByTestId('sync-auth-status')).toBeInTheDocument()
    expect(screen.getByTestId('sync-sign-out')).toBeInTheDocument()
    expect(screen.queryByTestId('sync-sign-in')).not.toBeInTheDocument()
  })

  it('calls startAuth when sign-in button is clicked', () => {
    const sync = makeSyncMock()
    renderAndSwitchToData({ sync })

    fireEvent.click(screen.getByTestId('sync-sign-in'))
    expect(sync.startAuth).toHaveBeenCalledOnce()
  })

  it('shows confirmation when sign-out button is clicked', () => {
    const sync = makeSyncMock({ authStatus: { authenticated: true } })
    renderAndSwitchToData({ sync })

    fireEvent.click(screen.getByTestId('sync-sign-out'))
    expect(screen.getByTestId('sync-sign-out-confirm')).toBeInTheDocument()
    expect(screen.getByTestId('sync-sign-out-cancel')).toBeInTheDocument()
    expect(sync.signOut).not.toHaveBeenCalled()
  })

  it('calls signOut and disables hub when confirmation is accepted', async () => {
    const sync = makeSyncMock({ authStatus: { authenticated: true } })
    const onHubEnabledChange = vi.fn()
    renderAndSwitchToData({ sync, hubEnabled: true, onHubEnabledChange })

    fireEvent.click(screen.getByTestId('sync-sign-out'))
    fireEvent.click(screen.getByTestId('sync-sign-out-confirm'))
    expect(sync.signOut).toHaveBeenCalledOnce()
    await waitFor(() => expect(onHubEnabledChange).toHaveBeenCalledWith(false))
    expect(screen.queryByTestId('sync-sign-out-error')).not.toBeInTheDocument()
  })

  it('keeps hub and shows the error when signOut is refused', async () => {
    const sync = makeSyncMock({ authStatus: { authenticated: true } })
    ;(sync.signOut as Mock).mockResolvedValueOnce({ success: false, error: 'sync.signOutPasswordChanging' })
    const onHubEnabledChange = vi.fn()
    renderAndSwitchToData({ sync, hubEnabled: true, onHubEnabledChange })

    fireEvent.click(screen.getByTestId('sync-sign-out'))
    fireEvent.click(screen.getByTestId('sync-sign-out-confirm'))

    expect(await screen.findByTestId('sync-sign-out-error')).toHaveTextContent('sync.signOutPasswordChanging')
    expect(onHubEnabledChange).not.toHaveBeenCalled()
    expect(screen.getByTestId('sync-sign-out')).toBeInTheDocument()
  })

  it.each([
    [{ success: false, error: 'Cannot switch accounts while sync is in progress. Try again in a moment.', reason: 'syncBusy' }, 'sync.signOutBusy'],
    [{ success: false }, 'sync.authFailed'],
  ])('shows an i18n message for a refused signOut (%j)', async (refusal, expected) => {
    const sync = makeSyncMock({ authStatus: { authenticated: true } })
    ;(sync.signOut as Mock).mockResolvedValueOnce(refusal)
    renderAndSwitchToData({ sync, hubEnabled: true })

    fireEvent.click(screen.getByTestId('sync-sign-out'))
    fireEvent.click(screen.getByTestId('sync-sign-out-confirm'))

    expect(await screen.findByTestId('sync-sign-out-error')).toHaveTextContent(expected)
  })

  it('shows hub warning when hub is enabled and confirming disconnect', () => {
    const sync = makeSyncMock({ authStatus: { authenticated: true } })
    renderAndSwitchToData({ sync, hubEnabled: true })

    fireEvent.click(screen.getByTestId('sync-sign-out'))
    expect(screen.getByTestId('sync-disconnect-hub-warning')).toBeInTheDocument()
  })

  it('does not show hub warning when hub is disabled', () => {
    const sync = makeSyncMock({ authStatus: { authenticated: true } })
    renderAndSwitchToData({ sync, hubEnabled: false })

    fireEvent.click(screen.getByTestId('sync-sign-out'))
    expect(screen.queryByTestId('sync-disconnect-hub-warning')).not.toBeInTheDocument()
  })

  it('cancels sign-out when cancel is clicked', () => {
    const sync = makeSyncMock({ authStatus: { authenticated: true } })
    renderAndSwitchToData({ sync })

    fireEvent.click(screen.getByTestId('sync-sign-out'))
    fireEvent.click(screen.getByTestId('sync-sign-out-cancel'))
    expect(screen.getByTestId('sync-sign-out')).toBeInTheDocument()
    expect(sync.signOut).not.toHaveBeenCalled()
  })

  it('shows password set indicator when hasPassword is true', () => {
    renderAndSwitchToData({ sync: makeSyncMock({ hasPassword: true }) })

    expect(screen.getByTestId('sync-password-set')).toBeInTheDocument()
    expect(screen.queryByTestId('sync-password-input')).not.toBeInTheDocument()
  })

  it('shows password input when hasPassword is false', () => {
    renderAndSwitchToData()

    expect(screen.getByTestId('sync-password-input')).toBeInTheDocument()
    expect(screen.queryByTestId('sync-password-set')).not.toBeInTheDocument()
  })

  it('shows the Set form under an unreadable-password warning with Retry when the stored password cannot be decrypted', () => {
    const sync = makeSyncMock({ authStatus: { authenticated: true }, passwordStatus: 'decryptFailed', hasRemotePassword: true })
    renderAndSwitchToData({ sync })

    expect(screen.getByTestId('sync-stored-password-unreadable-warning')).toHaveTextContent('sync.storedPasswordUnreadable')
    expect(screen.getByTestId('sync-existing-password-hint')).toBeInTheDocument()
    expect(screen.getByTestId('sync-password-input')).toBeInTheDocument()
    expect(screen.getByTestId('sync-password-save')).toBeInTheDocument()
    expect(screen.queryByTestId('sync-password-set')).not.toBeInTheDocument()

    fireEvent.click(screen.getByTestId('sync-password-status-retry-btn'))
    expect(sync.refreshPasswordStatus).toHaveBeenCalledTimes(1)
    expect(sync.refreshStatus).not.toHaveBeenCalled()
  })

  it('hides Set, Change, Re-enter and Retry and shows the keychain notice when the OS keychain is unavailable', () => {
    const sync = makeSyncMock({ authStatus: { authenticated: true }, passwordStatus: 'keystoreUnavailable', hasRemotePassword: true })
    renderAndSwitchToData({ sync })

    expect(screen.getByTestId('sync-keystore-unavailable')).toHaveTextContent('sync.keystoreUnavailableNotice')
    expect(screen.queryByTestId('sync-password-input')).not.toBeInTheDocument()
    expect(screen.queryByTestId('sync-password-save')).not.toBeInTheDocument()
    expect(screen.queryByTestId('sync-password-change-btn')).not.toBeInTheDocument()
    expect(screen.queryByTestId('sync-password-reenter-btn')).not.toBeInTheDocument()
    expect(screen.queryByTestId('sync-password-status-retry-btn')).not.toBeInTheDocument()
  })

  it.each([
    { name: 'readable', overrides: { hasPassword: true } },
    { name: 'noPasswordFile', overrides: {} },
  ])('shows no password status notice or Retry when the status is $name', ({ overrides }) => {
    renderAndSwitchToData({ sync: makeSyncMock({ authStatus: { authenticated: true }, ...overrides }) })

    expect(screen.queryByTestId('sync-stored-password-unreadable')).not.toBeInTheDocument()
    expect(screen.queryByTestId('sync-keystore-unavailable')).not.toBeInTheDocument()
    expect(screen.queryByTestId('sync-password-status-retry-btn')).not.toBeInTheDocument()
  })

  it('disables sync buttons when not fully configured', () => {
    renderAndSwitchToData()

    expect(screen.getByTestId('sync-now')).toBeDisabled()
  })

  it('enables sync-now when fully configured (reset requires checkbox selection)', () => {
    renderAndSwitchToData({ sync: makeSyncMock(FULLY_CONFIGURED) })

    expect(screen.getByTestId('sync-now')).not.toBeDisabled()
  })

  it('calls syncNow with favorites scope when sync button clicked (no keyboard)', async () => {
    const sync = makeSyncMock(FULLY_CONFIGURED)
    renderAndSwitchToData({ sync })

    fireEvent.click(screen.getByTestId('sync-now'))
    await waitFor(() => {
      expect(sync.syncNow).toHaveBeenCalledWith('download', 'favorites')
    })
    await waitFor(() => {
      expect(sync.syncNow).toHaveBeenCalledWith('upload', 'favorites')
    })
  })

  it('calls syncNow with favorites and keyboard scope when connected', async () => {
    const sync = makeSyncMock(FULLY_CONFIGURED)
    renderAndSwitchToData({ sync, connectedKeyboardUid: '0xABCD' })

    fireEvent.click(screen.getByTestId('sync-now'))
    await waitFor(() => {
      expect(sync.syncNow).toHaveBeenCalledWith('download', 'favorites')
      expect(sync.syncNow).toHaveBeenCalledWith('download', { keyboard: '0xABCD' })
      expect(sync.syncNow).toHaveBeenCalledWith('upload', 'favorites')
      expect(sync.syncNow).toHaveBeenCalledWith('upload', { keyboard: '0xABCD' })
    })
  })

  it('calls onClose when backdrop is clicked', () => {
    render(<SettingsModal sync={makeSyncMock()} {...defaultProps} onClose={onClose} />)

    fireEvent.click(screen.getByTestId('settings-backdrop'))
    expect(onClose).toHaveBeenCalledOnce()
  })

  it('does not call onClose when modal content is clicked', () => {
    render(<SettingsModal sync={makeSyncMock()} {...defaultProps} onClose={onClose} />)

    fireEvent.click(screen.getByTestId('settings-modal'))
    expect(onClose).not.toHaveBeenCalled()
  })

  it('calls onClose when close button is clicked', () => {
    render(<SettingsModal sync={makeSyncMock()} {...defaultProps} onClose={onClose} />)

    fireEvent.click(screen.getByTestId('settings-close'))
    expect(onClose).toHaveBeenCalledOnce()
  })

  it('hides close button and prevents backdrop close while busy', async () => {
    let resolveSet: (value: { success: boolean }) => void
    const setPromise = new Promise<{ success: boolean }>((resolve) => { resolveSet = resolve })
    const sync = makeSyncMock({
      setPassword: vi.fn().mockReturnValue(setPromise),
      validatePassword: vi.fn().mockResolvedValue({ score: 4, feedback: [] }),
    })
    renderAndSwitchToData({ sync })

    fireEvent.change(screen.getByTestId('sync-password-input'), { target: { value: 'Str0ng!Pass99' } })
    await waitFor(() => {
      expect(screen.getByTestId('sync-password-save')).not.toBeDisabled()
    })

    fireEvent.click(screen.getByTestId('sync-password-save'))

    await waitFor(() => {
      expect(screen.queryByTestId('settings-close')).not.toBeInTheDocument()
    })

    fireEvent.click(screen.getByTestId('settings-backdrop'))
    expect(onClose).not.toHaveBeenCalled()

    resolveSet!({ success: true })

    await waitFor(() => {
      expect(screen.getByTestId('settings-close')).toBeInTheDocument()
    })
  })

  it('enables auto-sync and triggers download when start button is clicked', async () => {
    const sync = makeSyncMock(FULLY_CONFIGURED)
    renderAndSwitchToData({ sync })

    fireEvent.click(screen.getByTestId('sync-auto-on'))

    await waitFor(() => {
      expect(sync.setConfig).toHaveBeenCalledWith({ autoSync: true })
    })
    await waitFor(() => {
      expect(sync.syncNow).toHaveBeenCalledWith('download', 'favorites')
    })
  })

  it('shows disable button when auto-sync is on', () => {
    renderAndSwitchToData({ sync: makeSyncMock(SYNC_ENABLED) })

    expect(screen.getByTestId('sync-auto-off')).toBeInTheDocument()
    expect(screen.queryByTestId('sync-auto-on')).not.toBeInTheDocument()
  })

  it('disables auto-sync when stop button is clicked', async () => {
    const sync = makeSyncMock(SYNC_ENABLED)
    renderAndSwitchToData({ sync })

    fireEvent.click(screen.getByTestId('sync-auto-off'))

    await waitFor(() => {
      expect(sync.setConfig).toHaveBeenCalledWith({ autoSync: false })
    })
    expect(sync.syncNow).not.toHaveBeenCalled()
  })

  it('allows disabling auto-sync even when not authenticated', async () => {
    const sync = makeSyncMock({ config: { ...DEFAULT_APP_CONFIG, autoSync: true } })
    renderAndSwitchToData({ sync })

    const stopBtn = screen.getByTestId('sync-auto-off')
    expect(stopBtn).not.toBeDisabled()
    fireEvent.click(stopBtn)

    await waitFor(() => {
      expect(sync.setConfig).toHaveBeenCalledWith({ autoSync: false })
    })
  })

  it('shows authenticating state while sign-in is in progress', async () => {
    let resolveAuth: () => void
    const authPromise = new Promise<void>((resolve) => { resolveAuth = resolve })
    renderAndSwitchToData({
      sync: makeSyncMock({ startAuth: vi.fn().mockReturnValue(authPromise) }),
    })

    fireEvent.click(screen.getByTestId('sync-sign-in'))

    await waitFor(() => {
      expect(screen.getByTestId('sync-sign-in')).toBeDisabled()
      expect(screen.getByTestId('sync-sign-in')).toHaveTextContent('sync.authenticating')
    })

    resolveAuth!()
    await waitFor(() => {
      expect(screen.getByTestId('sync-sign-in')).not.toBeDisabled()
      expect(screen.getByTestId('sync-sign-in')).toHaveTextContent('sync.signIn')
    })
  })

  it('shows auth error when sign-in fails', async () => {
    renderAndSwitchToData({
      sync: makeSyncMock({ startAuth: vi.fn().mockRejectedValue(new Error('OAuth error')) }),
    })

    fireEvent.click(screen.getByTestId('sync-sign-in'))

    await waitFor(() => {
      expect(screen.getByTestId('sync-auth-error')).toHaveTextContent('OAuth error')
    })
    expect(screen.getByTestId('sync-sign-in')).not.toBeDisabled()
  })

  it('shows the translated busy message when sign-in is refused while sync runs', async () => {
    renderAndSwitchToData({
      sync: makeSyncMock({
        startAuth: vi.fn().mockRejectedValue(new SyncAuthStartError('Cannot switch accounts while sync is in progress.', 'syncBusy')),
      }),
    })

    fireEvent.click(screen.getByTestId('sync-sign-in'))

    await waitFor(() => {
      expect(screen.getByTestId('sync-auth-error')).toHaveTextContent('sync.signInBusy')
    })
  })

  it('hides password controls and shows busy banner while setting password', async () => {
    let resolveSet: (value: { success: boolean }) => void
    const setPromise = new Promise<{ success: boolean }>((resolve) => { resolveSet = resolve })
    const sync = makeSyncMock({
      setPassword: vi.fn().mockReturnValue(setPromise),
      validatePassword: vi.fn().mockResolvedValue({ score: 4, feedback: [] }),
    })
    renderAndSwitchToData({ sync })

    fireEvent.change(screen.getByTestId('sync-password-input'), { target: { value: 'Str0ng!Pass99' } })

    await waitFor(() => {
      expect(screen.getByTestId('sync-password-save')).not.toBeDisabled()
    })

    fireEvent.click(screen.getByTestId('sync-password-save'))

    await waitFor(() => {
      expect(screen.getByTestId('sync-password-busy')).toBeInTheDocument()
      expect(screen.getByTestId('sync-password-busy')).toHaveTextContent('sync.settingPassword')
      expect(screen.queryByTestId('sync-password-save')).not.toBeInTheDocument()
      expect(screen.getByTestId('sync-password-input')).toBeDisabled()
    })

    resolveSet!({ success: true })

    await waitFor(() => {
      expect(screen.queryByTestId('sync-password-busy')).not.toBeInTheDocument()
    })
  })

  it('hides change password controls and shows busy banner while saving', async () => {
    let resolveChange: (value: { success: boolean }) => void
    const changePromise = new Promise<{ success: boolean }>((resolve) => { resolveChange = resolve })
    const sync = makeSyncMock({
      ...FULLY_CONFIGURED,
      changePassword: vi.fn().mockReturnValue(changePromise),
      validatePassword: vi.fn().mockResolvedValue({ score: 4, feedback: [] }),
    })
    renderAndSwitchToData({ sync })

    fireEvent.click(screen.getByTestId('sync-password-change-btn'))
    fireEvent.change(screen.getByTestId('sync-password-input'), { target: { value: 'NewStr0ng!Pass' } })

    await waitFor(() => {
      expect(screen.getByTestId('sync-password-save')).not.toBeDisabled()
    })

    fireEvent.click(screen.getByTestId('sync-password-save'))

    await waitFor(() => {
      expect(screen.getByTestId('sync-password-busy')).toBeInTheDocument()
      expect(screen.getByTestId('sync-password-busy')).toHaveTextContent('sync.changingPassword')
      expect(screen.queryByTestId('sync-password-save')).not.toBeInTheDocument()
      expect(screen.queryByTestId('sync-password-reset-cancel')).not.toBeInTheDocument()
      expect(screen.getByTestId('sync-password-input')).toBeDisabled()
    })

    resolveChange!({ success: true })

    await waitFor(() => {
      expect(screen.getByTestId('sync-password-set')).toBeInTheDocument()
    })
  })

  it('shows syncing status in sync status section', () => {
    renderAndSwitchToData({
      sync: makeSyncMock({
        ...SYNC_ENABLED,
        syncStatus: 'syncing',
        progress: {
          direction: 'download',
          status: 'syncing',
          syncUnit: 'favorites/tapDance',
          current: 2,
          total: 5,
        },
      }),
    })

    expect(screen.getByTestId('sync-status-label')).toHaveTextContent('statusBar.sync.syncing')
    expect(screen.getByTestId('sync-status-progress')).toHaveTextContent('2 / 5')
    expect(screen.getByTestId('sync-status-unit')).toHaveTextContent('favorites/tapDance')
  })

  it('shows "not synced yet" when sync is not enabled', () => {
    renderAndSwitchToData()

    expect(screen.getByTestId('sync-status-label')).toHaveTextContent('sync.noSyncYet')
  })

  it('shows success status with timestamp', () => {
    renderAndSwitchToData({
      sync: makeSyncMock({
        ...SYNC_ENABLED,
        syncStatus: 'synced',
        lastSyncResult: { status: 'success', timestamp: Date.now() },
      }),
    })

    expect(screen.getByTestId('sync-status-label')).toHaveTextContent('statusBar.sync.synced')
    expect(screen.getByTestId('sync-status-time')).toBeInTheDocument()
    expect(screen.queryByTestId('sync-status-error-message')).not.toBeInTheDocument()
  })

  it('shows error status with message', () => {
    renderAndSwitchToData({
      sync: makeSyncMock({
        ...SYNC_ENABLED,
        syncStatus: 'error',
        lastSyncResult: { status: 'error', message: 'Drive API 403', timestamp: Date.now() },
      }),
    })

    expect(screen.getByTestId('sync-status-label')).toHaveTextContent('statusBar.sync.error')
    expect(screen.getByTestId('sync-status-error-message')).toHaveTextContent('Drive API 403')
  })

  it('shows partial status with failed units list', () => {
    renderAndSwitchToData({
      sync: makeSyncMock({
        ...SYNC_ENABLED,
        syncStatus: 'partial',
        lastSyncResult: {
          status: 'partial',
          message: '2 sync unit(s) failed',
          failedUnits: ['favorites/tapDance', 'favorites/macro'],
          timestamp: Date.now(),
        },
      }),
    })

    expect(screen.getByTestId('sync-status-label')).toHaveTextContent('statusBar.sync.partial')
    expect(screen.getByTestId('sync-status-partial-details')).toBeInTheDocument()
    expect(screen.getByTestId('sync-status-partial-details')).toHaveTextContent('favorites/tapDance')
    expect(screen.getByTestId('sync-status-partial-details')).toHaveTextContent('favorites/macro')
  })

  it('shows pending status when hasPendingChanges is true', () => {
    renderAndSwitchToData({
      sync: makeSyncMock({
        ...SYNC_ENABLED,
        syncStatus: 'pending',
        hasPendingChanges: true,
        lastSyncResult: { status: 'success', timestamp: Date.now() },
      }),
    })

    expect(screen.getByTestId('sync-status-label')).toHaveTextContent('statusBar.sync.pending')
    expect(screen.getByTestId('sync-status-time')).toBeInTheDocument()
  })

  it('shows synced from terminal progress before lastSyncResult lands', () => {
    renderAndSwitchToData({
      sync: makeSyncMock({
        ...SYNC_ENABLED,
        syncStatus: 'synced',
        progress: { direction: 'upload', status: 'success' },
        lastSyncResult: null,
      }),
    })

    expect(screen.getByTestId('sync-status-label')).toHaveTextContent('statusBar.sync.synced')
  })

  it('validates password and shows strength meter', async () => {
    const sync = makeSyncMock({
      validatePassword: vi.fn().mockResolvedValue({ score: 2, feedback: ['Add a number'] }),
    })
    renderAndSwitchToData({ sync })

    fireEvent.change(screen.getByTestId('sync-password-input'), { target: { value: 'weak' } })

    await waitFor(() => {
      expect(sync.validatePassword).toHaveBeenCalledWith('weak')
    })

    await waitFor(() => {
      expect(screen.getByText('Add a number')).toBeInTheDocument()
    })
  })

  describe('tabs', () => {
    it('renders Tools, Data, Notification, and About tabs', () => {
      render(<SettingsModal sync={makeSyncMock()} {...defaultProps} onClose={onClose} />)

      expect(screen.getByTestId('settings-tab-tools')).toBeInTheDocument()
      expect(screen.getByTestId('settings-tab-data')).toBeInTheDocument()
      expect(screen.getByTestId('settings-tab-notification')).toBeInTheDocument()
      expect(screen.getByTestId('settings-tab-about')).toBeInTheDocument()
    })

    it('shows Tools tab content by default', () => {
      render(<SettingsModal sync={makeSyncMock()} {...defaultProps} onClose={onClose} />)

      expect(screen.getByTestId('settings-theme-packs-row')).toBeInTheDocument()
      expect(screen.queryByTestId('sync-sign-in')).not.toBeInTheDocument()
    })

    it('switches to Data tab showing sync content', () => {
      render(<SettingsModal sync={makeSyncMock()} {...defaultProps} onClose={onClose} />)

      fireEvent.click(screen.getByTestId('settings-tab-data'))

      expect(screen.getByTestId('sync-sign-in')).toBeInTheDocument()
      expect(screen.queryByTestId('settings-theme-packs-row')).not.toBeInTheDocument()
    })

  })

  describe('Defaults section (Tools tab)', () => {
    it('renders default layout selector', () => {
      renderAndSwitchToTools()
      expect(screen.getByTestId('settings-default-layout-selector')).toBeInTheDocument()
    })

    it('renders default auto advance toggle', () => {
      renderAndSwitchToTools()
      expect(screen.getByTestId('settings-default-auto-advance-toggle')).toBeInTheDocument()
    })

    it('calls onDefaultLayoutChange when layout selector changes', () => {
      const onDefaultLayoutChange = vi.fn()
      renderAndSwitchToTools({ onDefaultLayoutChange })

      fireEvent.change(screen.getByTestId('settings-default-layout-selector'), { target: { value: 'dvorak' } })
      expect(onDefaultLayoutChange).toHaveBeenCalledWith('dvorak')
    })

    it('calls onDefaultAutoAdvanceChange when toggle is clicked', () => {
      const onDefaultAutoAdvanceChange = vi.fn()
      renderAndSwitchToTools({ defaultAutoAdvance: true, onDefaultAutoAdvanceChange })

      fireEvent.click(screen.getByTestId('settings-default-auto-advance-toggle'))
      expect(onDefaultAutoAdvanceChange).toHaveBeenCalledWith(false)
    })

    it('reflects defaultAutoAdvance off state', () => {
      renderAndSwitchToTools({ defaultAutoAdvance: false })
      const toggle = screen.getByTestId('settings-default-auto-advance-toggle')
      expect(toggle.getAttribute('aria-checked')).toBe('false')
    })
  })

  describe('Theme packs section (Tools tab)', () => {
    it('renders theme packs manage row with edit button', () => {
      renderAndSwitchToTools()

      expect(screen.getByTestId('settings-theme-packs-row')).toBeInTheDocument()
      expect(screen.getByTestId('settings-theme-packs-button')).toBeInTheDocument()
    })
  })

  describe('Auto launch / Tray resident section (Tools tab)', () => {
    it('renders auto launch toggle off by default', () => {
      renderAndSwitchToTools()
      const toggle = screen.getByTestId('settings-auto-launch-toggle')
      expect(toggle).toBeInTheDocument()
      expect(toggle.getAttribute('aria-checked')).toBe('false')
    })

    it('renders tray resident toggle off by default', () => {
      renderAndSwitchToTools()
      const toggle = screen.getByTestId('settings-tray-resident-toggle')
      expect(toggle).toBeInTheDocument()
      expect(toggle.getAttribute('aria-checked')).toBe('false')
    })

    it('calls appConfig.set with autoLaunch true when auto launch toggle is clicked', () => {
      renderAndSwitchToTools()

      fireEvent.click(screen.getByTestId('settings-auto-launch-toggle'))
      expect(mockAppConfigSet).toHaveBeenCalledWith('autoLaunch', true)
    })

    it('calls appConfig.set with trayResident true when tray resident toggle is clicked', () => {
      renderAndSwitchToTools()

      fireEvent.click(screen.getByTestId('settings-tray-resident-toggle'))
      expect(mockAppConfigSet).toHaveBeenCalledWith('trayResident', true)
    })

    it('renders restore last session toggle on by default', () => {
      renderAndSwitchToTools()
      const toggle = screen.getByTestId('settings-restore-last-session-toggle')
      expect(toggle).toBeInTheDocument()
      expect(toggle.getAttribute('aria-checked')).toBe('true')
    })

    it('calls appConfig.set with restoreLastSession false when its toggle is clicked', () => {
      renderAndSwitchToTools()

      fireEvent.click(screen.getByTestId('settings-restore-last-session-toggle'))
      expect(mockAppConfigSet).toHaveBeenCalledWith('restoreLastSession', false)
    })

    it('renders startInTray toggle disabled when trayResident is off', () => {
      renderAndSwitchToTools()
      const toggle = screen.getByTestId('settings-start-in-tray-toggle')
      expect(toggle).toBeInTheDocument()
      expect(toggle).toBeDisabled()
      expect(toggle.getAttribute('aria-checked')).toBe('false')
    })

    it('renders startInTray toggle enabled when trayResident is on', () => {
      mockAppConfigState.trayResident = true
      renderAndSwitchToTools()

      const toggle = screen.getByTestId('settings-start-in-tray-toggle')
      expect(toggle).not.toBeDisabled()
    })

    it('calls appConfig.set with startInTray true when trayResident is on and its toggle is clicked', () => {
      mockAppConfigState.trayResident = true
      renderAndSwitchToTools()

      fireEvent.click(screen.getByTestId('settings-start-in-tray-toggle'))
      expect(mockAppConfigSet).toHaveBeenCalledWith('startInTray', true)
    })

    it('turning trayResident off also sets startInTray false when it was on', () => {
      mockAppConfigState.trayResident = true
      mockAppConfigState.startInTray = true
      renderAndSwitchToTools()

      fireEvent.click(screen.getByTestId('settings-tray-resident-toggle'))

      expect(mockAppConfigSet).toHaveBeenCalledWith('trayResident', false)
      expect(mockAppConfigSet).toHaveBeenCalledWith('startInTray', false)
    })

    it('turning trayResident off does not touch startInTray when it was already off', () => {
      mockAppConfigState.trayResident = true
      mockAppConfigState.startInTray = false
      renderAndSwitchToTools()

      fireEvent.click(screen.getByTestId('settings-tray-resident-toggle'))

      expect(mockAppConfigSet).toHaveBeenCalledWith('trayResident', false)
      expect(mockAppConfigSet).not.toHaveBeenCalledWith('startInTray', false)
    })
  })

  describe('Debug Mode (Tools tab)', () => {
    it('renders the debug mode toggle off by default', () => {
      renderAndSwitchToTools()
      const toggle = screen.getByTestId('settings-debug-mode-toggle')
      expect(toggle.getAttribute('aria-checked')).toBe('false')
      expect(screen.getByTestId('settings-debug-mode-row')).toHaveTextContent('settings.debugMode')
    })

    it('calls appConfig.set with debugMode true when its toggle is clicked', () => {
      renderAndSwitchToTools()

      fireEvent.click(screen.getByTestId('settings-debug-mode-toggle'))
      expect(mockAppConfigSet).toHaveBeenCalledWith('debugMode', true)
    })

    it('calls appConfig.set with debugMode false when it is on and its toggle is clicked', () => {
      mockAppConfigState.debugMode = true
      renderAndSwitchToTools()

      const toggle = screen.getByTestId('settings-debug-mode-toggle')
      expect(toggle.getAttribute('aria-checked')).toBe('true')
      fireEvent.click(toggle)
      expect(mockAppConfigSet).toHaveBeenCalledWith('debugMode', false)
    })

    it('shows the log folder under the toggle when debug mode is on', async () => {
      mockAppConfigState.debugMode = true
      renderAndSwitchToTools()

      expect(await screen.findByTestId('settings-debug-mode-log-path')).toHaveTextContent('settings.debugModeLogPath')
      expect(mockAppConfigLogDir).toHaveBeenCalledTimes(1)
    })

    it('does not show the log folder when debug mode is off', async () => {
      renderAndSwitchToTools()

      await waitFor(() => expect(mockAppConfigLogDir).toHaveBeenCalled())
      await Promise.resolve()
      expect(screen.queryByTestId('settings-debug-mode-log-path')).not.toBeInTheDocument()
    })

    it('does not show the log folder when it cannot be read', async () => {
      mockAppConfigState.debugMode = true
      mockAppConfigLogDir.mockRejectedValue(new Error('unavailable'))
      renderAndSwitchToTools()

      await waitFor(() => expect(mockAppConfigLogDir).toHaveBeenCalled())
      await Promise.resolve()
      expect(screen.queryByTestId('settings-debug-mode-log-path')).not.toBeInTheDocument()
      expect(screen.getByTestId('settings-debug-mode-row')).toBeInTheDocument()
    })
  })

  describe('MCP integration (Tools tab)', () => {
    it('is off by default, shows no status, and turns on when clicked', () => {
      renderAndSwitchToTools()
      const toggle = screen.getByTestId('settings-mcp-toggle')
      expect(toggle.getAttribute('aria-checked')).toBe('false')
      expect(screen.queryByTestId('settings-mcp-status')).not.toBeInTheDocument()
      expect(screen.queryByTestId('settings-mcp-client-config')).not.toBeInTheDocument()
      expect(mockMcpStatus).not.toHaveBeenCalled()
      fireEvent.click(toggle)
      expect(mockAppConfigSet).toHaveBeenCalledWith('mcpEnabled', true)
    })

    it('shows the status when on, and turns off when clicked', async () => {
      mockAppConfigState.mcpEnabled = true
      renderAndSwitchToTools()
      await waitFor(() => expect(mockMcpStatus).toHaveBeenCalled())
      expect(await screen.findByTestId('settings-mcp-status')).toHaveTextContent('settings.mcpStatusListening')
      expect(screen.queryByTestId('settings-mcp-backup-note')).not.toBeInTheDocument()
      expect(screen.getByTestId('settings-mcp-snippet')).toHaveTextContent('/usr/bin/pipette-mcp')
      fireEvent.click(screen.getByTestId('settings-mcp-toggle'))
      expect(mockAppConfigSet).toHaveBeenCalledWith('mcpEnabled', false)
    })

    it('shows starting while the socket is not listening yet', async () => {
      mockAppConfigState.mcpEnabled = true
      mockMcpStatus.mockRejectedValue(new Error('unavailable'))
      renderAndSwitchToTools()
      await waitFor(() => expect(mockMcpStatus).toHaveBeenCalled())
      expect(screen.getByTestId('settings-mcp-status')).toHaveTextContent('settings.mcpStatusStarting')
    })

    it('shows why the socket could not be served', async () => {
      mockAppConfigState.mcpEnabled = true
      mockMcpStatus.mockResolvedValue({
        listening: false,
        error: 'address in use',
        clients: 0,
        endpoint: '/home/user/.config/pipette-desktop/mcp/pipette.sock',
        userData: '/home/user/.config/pipette-desktop',
        sidecarPath: '/usr/bin/pipette-mcp',
        canInstallSidecar: false,
        sidecarOutdated: false,
      })
      renderAndSwitchToTools()
      expect(await screen.findByTestId('settings-mcp-status')).toHaveTextContent('settings.mcpStatusFailed')
    })
  })

  describe('MCP auto-approve (Tools tab)', () => {
    it('is not offered while the integration is off', () => {
      mockAppConfigState.mcpAutoApprove = true
      renderAndSwitchToTools()
      expect(screen.queryByTestId('settings-mcp-auto-approve-row')).not.toBeInTheDocument()
    })

    it('is off by default, says it writes without asking, and turns on when clicked', () => {
      mockAppConfigState.mcpEnabled = true
      renderAndSwitchToTools()
      const row = screen.getByTestId('settings-mcp-auto-approve-row')
      expect(row).toHaveTextContent('settings.mcpAutoApproveDescription')
      const toggle = screen.getByTestId('settings-mcp-auto-approve-toggle')
      expect(toggle.getAttribute('aria-checked')).toBe('false')
      fireEvent.click(toggle)
      expect(mockAppConfigSet).toHaveBeenCalledWith('mcpAutoApprove', true)
    })

    it('turns off when clicked while on', () => {
      mockAppConfigState.mcpEnabled = true
      mockAppConfigState.mcpAutoApprove = true
      renderAndSwitchToTools()
      const toggle = screen.getByTestId('settings-mcp-auto-approve-toggle')
      expect(toggle.getAttribute('aria-checked')).toBe('true')
      fireEvent.click(toggle)
      expect(mockAppConfigSet).toHaveBeenCalledWith('mcpAutoApprove', false)
    })
  })

  describe('Security section (Tools tab)', () => {
    it('renders auto lock time selector with default value', () => {
      renderAndSwitchToTools()
      const selector = screen.getByTestId('settings-auto-lock-time-selector')
      expect(selector).toBeInTheDocument()
      expect(selector).toHaveValue('10')
    })

    it('auto lock time selector has 6 options (10-60 in 10-min steps)', () => {
      renderAndSwitchToTools()
      const selector = screen.getByTestId('settings-auto-lock-time-selector')
      const options = selector.querySelectorAll('option')
      expect(options).toHaveLength(6)
    })

    it('calls onAutoLockTimeChange when selector changes', () => {
      const onAutoLockTimeChange = vi.fn()
      renderAndSwitchToTools({ onAutoLockTimeChange })

      fireEvent.change(screen.getByTestId('settings-auto-lock-time-selector'), { target: { value: '30' } })
      expect(onAutoLockTimeChange).toHaveBeenCalledWith(30)
    })

    it('reflects current autoLockTime value', () => {
      renderAndSwitchToTools({ autoLockTime: 50 as const })
      expect(screen.getByTestId('settings-auto-lock-time-selector')).toHaveValue('50')
    })

  })

  describe('Language selector (Tools tab)', () => {
    it('renders the language row with edit button', () => {
      renderAndSwitchToTools()
      expect(screen.getByTestId('settings-language-row')).toBeInTheDocument()
      expect(screen.getByTestId('settings-language-packs-button')).toBeInTheDocument()
    })
  })

  describe('Hub settings (Data tab)', () => {
    it('shows hub toggle on Data tab', () => {
      renderAndSwitchToData()

      expect(screen.getByTestId('hub-enable-toggle')).toBeInTheDocument()
      expect(screen.queryByTestId('settings-theme-packs-row')).not.toBeInTheDocument()
    })

    it('shows enabled status when hub is enabled', () => {
      renderAndSwitchToData({ hubEnabled: true })
      expect(screen.getByTestId('hub-enabled-status')).toBeInTheDocument()
    })

    it('shows confirmation when disconnect button is clicked', () => {
      const onHubEnabledChange = vi.fn()
      renderAndSwitchToData({ hubEnabled: true, onHubEnabledChange })

      fireEvent.click(screen.getByTestId('hub-enable-toggle'))
      expect(screen.getByTestId('hub-disconnect-confirm')).toBeInTheDocument()
      expect(screen.getByTestId('hub-disconnect-cancel')).toBeInTheDocument()
      expect(onHubEnabledChange).not.toHaveBeenCalled()
    })

    it('calls onHubEnabledChange with false when confirmation is accepted', () => {
      const onHubEnabledChange = vi.fn()
      renderAndSwitchToData({ hubEnabled: true, onHubEnabledChange })

      fireEvent.click(screen.getByTestId('hub-enable-toggle'))
      fireEvent.click(screen.getByTestId('hub-disconnect-confirm'))
      expect(onHubEnabledChange).toHaveBeenCalledWith(false)
    })

    it('cancels hub disconnect when cancel is clicked', () => {
      const onHubEnabledChange = vi.fn()
      renderAndSwitchToData({ hubEnabled: true, onHubEnabledChange })

      fireEvent.click(screen.getByTestId('hub-enable-toggle'))
      fireEvent.click(screen.getByTestId('hub-disconnect-cancel'))
      expect(screen.getByTestId('hub-enable-toggle')).toBeInTheDocument()
      expect(onHubEnabledChange).not.toHaveBeenCalled()
    })

    it('calls onHubEnabledChange with true when enable button is clicked while authenticated', () => {
      const onHubEnabledChange = vi.fn()
      renderAndSwitchToData({ hubEnabled: false, hubAuthenticated: true, onHubEnabledChange })
      fireEvent.click(screen.getByTestId('hub-enable-toggle'))
      expect(onHubEnabledChange).toHaveBeenCalledWith(true)
    })

    it('disables hub enable button when not authenticated', () => {
      const onHubEnabledChange = vi.fn()
      renderAndSwitchToData({ hubEnabled: false, hubAuthenticated: false, onHubEnabledChange })
      const button = screen.getByTestId('hub-enable-toggle')
      expect(button).toBeDisabled()
      fireEvent.click(button)
      expect(onHubEnabledChange).not.toHaveBeenCalled()
    })

    it('shows auth required message below connect button when not authenticated and disabled', () => {
      renderAndSwitchToData({ hubEnabled: false, hubAuthenticated: false })

      expect(screen.getByTestId('hub-requires-auth')).toBeInTheDocument()
      expect(screen.queryByTestId('hub-post-list')).not.toBeInTheDocument()
    })

    it('clears saved indicator timeout on unmount', async () => {
      const clearTimeoutSpy = vi.spyOn(global, 'clearTimeout')
      const onHubDisplayNameChange = vi.fn().mockResolvedValue({ success: true })
      const { unmount } = renderAndSwitchToData({
        hubEnabled: true,
        hubAuthenticated: true,
        hubDisplayName: 'Alice',
        onHubDisplayNameChange,
      })

      const input = screen.getByTestId('hub-display-name-input')
      fireEvent.change(input, { target: { value: 'Bob' } })
      fireEvent.click(screen.getByTestId('hub-display-name-save'))

      await waitFor(() => {
        expect(onHubDisplayNameChange).toHaveBeenCalledWith('Bob')
      })

      clearTimeoutSpy.mockClear()
      unmount()

      expect(clearTimeoutSpy).toHaveBeenCalled()
      clearTimeoutSpy.mockRestore()
    })

    describe('display name empty save prevention', () => {
      it('disables save button when input is cleared to empty', () => {
        const onHubDisplayNameChange = vi.fn().mockResolvedValue({ success: true })
        renderAndSwitchToData({
          hubEnabled: true,
          hubAuthenticated: true,
          hubDisplayName: 'Alice',
          onHubDisplayNameChange,
        })

        const input = screen.getByTestId('hub-display-name-input')
        fireEvent.change(input, { target: { value: '' } })

        const saveBtn = screen.getByTestId('hub-display-name-save')
        expect(saveBtn).toBeDisabled()
      })

      it('disables save button when input is whitespace only', () => {
        const onHubDisplayNameChange = vi.fn().mockResolvedValue({ success: true })
        renderAndSwitchToData({
          hubEnabled: true,
          hubAuthenticated: true,
          hubDisplayName: 'Alice',
          onHubDisplayNameChange,
        })

        const input = screen.getByTestId('hub-display-name-input')
        fireEvent.change(input, { target: { value: '   ' } })

        const saveBtn = screen.getByTestId('hub-display-name-save')
        expect(saveBtn).toBeDisabled()
      })

      it('does not call onSave on Enter when input is empty', () => {
        const onHubDisplayNameChange = vi.fn().mockResolvedValue({ success: true })
        renderAndSwitchToData({
          hubEnabled: true,
          hubAuthenticated: true,
          hubDisplayName: 'Alice',
          onHubDisplayNameChange,
        })

        const input = screen.getByTestId('hub-display-name-input')
        fireEvent.change(input, { target: { value: '' } })
        fireEvent.keyDown(input, { key: 'Enter' })

        expect(onHubDisplayNameChange).not.toHaveBeenCalled()
      })

      it('does not call onSave on Enter when input is whitespace only', () => {
        const onHubDisplayNameChange = vi.fn().mockResolvedValue({ success: true })
        renderAndSwitchToData({
          hubEnabled: true,
          hubAuthenticated: true,
          hubDisplayName: 'Alice',
          onHubDisplayNameChange,
        })

        const input = screen.getByTestId('hub-display-name-input')
        fireEvent.change(input, { target: { value: '   ' } })
        fireEvent.keyDown(input, { key: 'Enter' })

        expect(onHubDisplayNameChange).not.toHaveBeenCalled()
      })

      it('shows required hint when display name is empty', () => {
        renderAndSwitchToData({
          hubEnabled: true,
          hubAuthenticated: true,
          hubDisplayName: null,
        })

        expect(screen.getByTestId('hub-display-name-required')).toHaveTextContent('hub.displayNameRequired')
      })

      it('does not show required hint when display name is set', () => {
        renderAndSwitchToData({
          hubEnabled: true,
          hubAuthenticated: true,
          hubDisplayName: 'Alice',
        })

        expect(screen.queryByTestId('hub-display-name-required')).not.toBeInTheDocument()
      })

      it('shows duplicate error when save returns DISPLAY_NAME_CONFLICT', async () => {
        const onHubDisplayNameChange = vi.fn().mockResolvedValue({
          success: false,
          error: HUB_ERROR_DISPLAY_NAME_CONFLICT,
        })
        renderAndSwitchToData({
          hubEnabled: true,
          hubAuthenticated: true,
          hubDisplayName: 'Alice',
          onHubDisplayNameChange,
        })

        const input = screen.getByTestId('hub-display-name-input')
        fireEvent.change(input, { target: { value: 'Bob' } })
        fireEvent.click(screen.getByTestId('hub-display-name-save'))

        await waitFor(() => {
          expect(screen.getByTestId('hub-display-name-error')).toHaveTextContent('hub.displayNameTaken')
        })
      })

      it('shows generic error when save fails without 409', async () => {
        const onHubDisplayNameChange = vi.fn().mockResolvedValue({
          success: false,
          error: 'Hub patch auth me failed: 500',
        })
        renderAndSwitchToData({
          hubEnabled: true,
          hubAuthenticated: true,
          hubDisplayName: 'Alice',
          onHubDisplayNameChange,
        })

        const input = screen.getByTestId('hub-display-name-input')
        fireEvent.change(input, { target: { value: 'Bob' } })
        fireEvent.click(screen.getByTestId('hub-display-name-save'))

        await waitFor(() => {
          expect(screen.getByTestId('hub-display-name-error')).toHaveTextContent('hub.displayNameSaveFailed')
        })
      })
    })
  })

  describe('input maxLength attributes', () => {
    it('display name input has maxLength=50', () => {
      renderAndSwitchToData({ hubEnabled: true, hubAuthenticated: true })
      const input = screen.getByTestId('hub-display-name-input')
      expect(input).toHaveAttribute('maxLength', '50')
    })
  })

  // Runs against both vialAPI implementations (notification-backends.ts):
  // the plain mock and the Tauri shim over a mocked Tauri IPC, both
  // answering with mockNotificationFetch.
  describe.each(notificationBackends(() => mockNotificationFetch()))('Notification tab ($name)', (backend) => {
    beforeEach(() => {
      backend.install(BASE_VIAL_API)
    })

    afterEach(() => {
      clearMocks()
      installBaseVialAPI()
    })

    function renderAndSwitchToNotification(props?: Partial<Parameters<typeof SettingsModal>[0]>) {
      const result = render(<SettingsModal sync={makeSyncMock()} {...defaultProps} onClose={onClose} {...props} />)
      fireEvent.click(screen.getByTestId('settings-tab-notification'))
      return result
    }

    it('renders notification tab', () => {
      render(<SettingsModal sync={makeSyncMock()} {...defaultProps} onClose={onClose} />)
      expect(screen.getByTestId('settings-tab-notification')).toBeInTheDocument()
    })

    it('fetches notifications when tab is activated', async () => {
      renderAndSwitchToNotification()

      await waitFor(() => {
        expect(mockNotificationFetch).toHaveBeenCalledOnce()
      })
    })

    it('shows empty message when no notifications', async () => {
      mockNotificationFetch.mockResolvedValueOnce({ success: true, notifications: [] })
      renderAndSwitchToNotification()

      await waitFor(() => {
        expect(screen.getByText('notification.empty')).toBeInTheDocument()
      })
    })

    it('renders notification cards when notifications exist', async () => {
      mockNotificationFetch.mockResolvedValueOnce({
        success: true,
        notifications: [
          { title: 'Update v2.0', body: 'New features', type: 'Info', publishedAt: '2025-06-01T00:00:00Z' },
          { title: 'Maintenance', body: 'Scheduled downtime', type: 'Warning', publishedAt: '2025-05-15T00:00:00Z' },
        ],
      })
      renderAndSwitchToNotification()

      await waitFor(() => {
        expect(screen.getByText('Update v2.0')).toBeInTheDocument()
      })
      expect(screen.getByText('Maintenance')).toBeInTheDocument()
    })

    it('shows at most 3 notifications sorted by date descending', async () => {
      mockNotificationFetch.mockResolvedValueOnce({
        success: true,
        notifications: [
          { title: 'Oldest', body: 'b1', type: 'Info', publishedAt: '2025-01-01T00:00:00Z' },
          { title: 'Newest', body: 'b2', type: 'Info', publishedAt: '2025-06-01T00:00:00Z' },
          { title: 'Middle', body: 'b3', type: 'Info', publishedAt: '2025-03-01T00:00:00Z' },
          { title: 'Hidden', body: 'b4', type: 'Info', publishedAt: '2024-12-01T00:00:00Z' },
        ],
      })
      renderAndSwitchToNotification()

      await waitFor(() => {
        expect(screen.getByText('Newest')).toBeInTheDocument()
      })
      expect(screen.getByText('Middle')).toBeInTheDocument()
      expect(screen.getByText('Oldest')).toBeInTheDocument()
      expect(screen.queryByText('Hidden')).not.toBeInTheDocument()
    })

    it('shows empty message when fetch fails', async () => {
      mockNotificationFetch.mockResolvedValueOnce({ success: false, error: 'Network error' })
      renderAndSwitchToNotification()

      await waitFor(() => {
        expect(screen.getByText('notification.empty')).toBeInTheDocument()
      })
    })

    it('shows empty message when fetch rejects', async () => {
      mockNotificationFetch.mockRejectedValueOnce(new Error('Network error'))
      renderAndSwitchToNotification()

      await waitFor(() => {
        expect(screen.getByText('notification.empty')).toBeInTheDocument()
      })
    })

    it('re-fetches when switching away during in-flight fetch and returning', async () => {
      let resolveFetch!: (value: NotificationFetchResult) => void
      mockNotificationFetch.mockReturnValueOnce(new Promise((resolve) => { resolveFetch = resolve }))

      render(<SettingsModal sync={makeSyncMock()} {...defaultProps} onClose={onClose} />)

      // Switch to notification tab - starts fetch
      fireEvent.click(screen.getByTestId('settings-tab-notification'))
      expect(mockNotificationFetch).toHaveBeenCalledOnce()

      // Switch away before fetch resolves
      fireEvent.click(screen.getByTestId('settings-tab-tools'))

      // Resolve the in-flight fetch (cancelled by cleanup)
      resolveFetch({ success: true, notifications: [{ title: 'Old', body: 'b', type: 'Info', publishedAt: '2025-01-01T00:00:00Z' }] })

      // Set up new mock for second fetch
      mockNotificationFetch.mockResolvedValueOnce({
        success: true,
        notifications: [{ title: 'Fresh', body: 'b', type: 'Info', publishedAt: '2025-06-01T00:00:00Z' }],
      })

      // Switch back to notification tab - should re-fetch
      fireEvent.click(screen.getByTestId('settings-tab-notification'))

      await waitFor(() => {
        expect(mockNotificationFetch).toHaveBeenCalledTimes(2)
      })
      await waitFor(() => {
        expect(screen.getByText('Fresh')).toBeInTheDocument()
      })
    })

    it('does not re-fetch when switching tabs after successful load', async () => {
      mockNotificationFetch.mockResolvedValueOnce({
        success: true,
        notifications: [{ title: 'Cached', body: 'b', type: 'Info', publishedAt: '2025-06-01T00:00:00Z' }],
      })
      renderAndSwitchToNotification()

      await waitFor(() => {
        expect(screen.getByText('Cached')).toBeInTheDocument()
      })

      // Switch away and back
      fireEvent.click(screen.getByTestId('settings-tab-tools'))
      fireEvent.click(screen.getByTestId('settings-tab-notification'))

      expect(mockNotificationFetch).toHaveBeenCalledOnce()
      expect(screen.getByText('Cached')).toBeInTheDocument()
    })

    it('has aria-live region for async updates', () => {
      renderAndSwitchToNotification()

      expect(screen.getByTestId('notification-tab-content')).toHaveAttribute('aria-live', 'polite')
    })

    it('renders notifications as semantic list items', async () => {
      mockNotificationFetch.mockResolvedValueOnce({
        success: true,
        notifications: [{ title: 'Test', body: 'body', type: 'Info', publishedAt: '2025-06-01T00:00:00Z' }],
      })
      renderAndSwitchToNotification()

      await waitFor(() => {
        expect(screen.getByText('Test')).toBeInTheDocument()
      })
      const list = screen.getByTestId('notification-tab-content').querySelector('ul')
      expect(list).toBeInTheDocument()
      expect(list!.querySelectorAll('li')).toHaveLength(1)
    })
  })

  describe('About tab', () => {
    function renderAndSwitchToAbout(props?: Partial<Parameters<typeof SettingsModal>[0]>) {
      const result = render(<SettingsModal sync={makeSyncMock()} {...defaultProps} onClose={onClose} {...props} />)
      fireEvent.click(screen.getByTestId('settings-tab-about'))
      return result
    }

    it('shows app icon, name, and version', () => {
      renderAndSwitchToAbout()

      expect(screen.getByTestId('about-app-icon')).toBeInTheDocument()
      expect(screen.getByTestId('about-app-name')).toHaveTextContent('Pipette')
      expect(screen.getByTestId('about-app-version')).toBeInTheDocument()
    })

    it('shows license info', () => {
      renderAndSwitchToAbout()

      expect(screen.getByTestId('about-license')).toBeInTheDocument()
    })

    it('shows legal content', () => {
      renderAndSwitchToAbout()

      expect(screen.getByTestId('about-legal-content')).toBeInTheDocument()
    })

    it('does not show other tab content when About is active', () => {
      renderAndSwitchToAbout()

      expect(screen.queryByTestId('settings-theme-packs-row')).not.toBeInTheDocument()
      expect(screen.queryByTestId('sync-sign-in')).not.toBeInTheDocument()
      expect(screen.queryByTestId('hub-enable-toggle')).not.toBeInTheDocument()
    })
  })

  // What is typed belongs to the form it was typed in, and a failed save
  // stays in sight also where the stored password's row takes the form's place.
  describe('sync password form (Data tab)', () => {
    const signedIn = { authStatus: { authenticated: true } }
    const unreadable = () => makeSyncMock({ ...signedIn, passwordStatus: 'decryptFailed' })
    const unset = () => makeSyncMock({ ...signedIn, passwordStatus: 'noPasswordFile' })
    const readable = () => makeSyncMock({ ...signedIn, hasPassword: true })

    function renderForm(sync: UseSyncReturn) {
      const view = renderAndSwitchToData({ sync })
      const update = (next: UseSyncReturn) =>
        view.rerender(<SettingsModal sync={next} {...defaultProps} onClose={onClose} />)
      return { update }
    }

    const input = () => screen.getByTestId<HTMLInputElement>('sync-password-input')

    async function type(value: string) {
      fireEvent.change(input(), { target: { value } })
      // The strength meter shows once the typed value is rated.
      await waitFor(() => expect(screen.getByTestId('sync-password-save')).toBeEnabled())
    }

    function expectEmptyForm() {
      expect(input().value).toBe('')
      expect(screen.getByTestId('sync-password-save')).toBeDisabled()
      expect(screen.queryByTestId('sync-password-error')).not.toBeInTheDocument()
    }

    it('starts a change empty after the stored password became readable again', async () => {
      const { update } = renderForm(unreadable())
      await type('an old entry')

      update(readable())
      fireEvent.click(screen.getByTestId('sync-password-change-btn'))

      expectEmptyForm()
    })

    it('does not keep what was typed once the stored password row takes the field', async () => {
      const { update } = renderForm(unreadable())
      await type('an old entry')

      update(readable())
      update(unreadable())

      expect(input().value).toBe('')
    })

    it.each([
      { order: 'before the save answers', statusFirst: true },
      { order: 'after the save answered', statusFirst: false },
    ])('shows a failed save when the password turns out stored $order', async ({ statusFirst }) => {
      let answer!: (result: SyncOperationResult) => void
      const save = vi.fn(() => new Promise<SyncOperationResult>((resolve) => { answer = resolve }))
      const { update } = renderForm({ ...unset(), setPassword: save })
      await type('strong-pass')
      fireEvent.click(screen.getByTestId('sync-password-save'))

      if (statusFirst) update({ ...readable(), setPassword: save })
      await act(async () => { answer({ success: false, error: 'sync.passwordSetFailed' }) })
      if (!statusFirst) update({ ...readable(), setPassword: save })

      expect(screen.getByTestId('sync-password-set')).toBeInTheDocument()
      expect(screen.getByTestId('sync-password-error')).toHaveTextContent('sync.passwordSetFailed')

      fireEvent.click(screen.getByTestId('sync-password-change-btn'))
      expectEmptyForm()
    })
  })

  describe('remote password check UI', () => {
    it('shows checking spinner when checkingRemotePassword is true', () => {
      renderAndSwitchToData({
        sync: makeSyncMock({ ...FULLY_CONFIGURED, hasPassword: false, checkingRemotePassword: true }),
      })

      expect(screen.getByTestId('sync-checking-remote')).toBeInTheDocument()
      expect(screen.queryByTestId('sync-password-input')).not.toBeInTheDocument()
    })

    it('shows existing password hint when hasRemotePassword is true', () => {
      renderAndSwitchToData({
        sync: makeSyncMock({ ...FULLY_CONFIGURED, hasPassword: false, hasRemotePassword: true }),
      })

      expect(screen.getByTestId('sync-existing-password-hint')).toBeInTheDocument()
    })

    it('does not show hint when hasRemotePassword is false', () => {
      renderAndSwitchToData({
        sync: makeSyncMock({ ...FULLY_CONFIGURED, hasPassword: false, hasRemotePassword: false }),
      })

      expect(screen.queryByTestId('sync-existing-password-hint')).not.toBeInTheDocument()
    })

    it('shows sync unavailable banner when syncUnavailable is true', () => {
      renderAndSwitchToData({
        sync: makeSyncMock({ ...FULLY_CONFIGURED, syncUnavailable: true }),
      })

      expect(screen.getByTestId('sync-unavailable')).toBeInTheDocument()
    })

    it('disables sync controls when syncUnavailable is true', () => {
      renderAndSwitchToData({
        sync: makeSyncMock({ ...FULLY_CONFIGURED, syncUnavailable: true }),
      })

      expect(screen.getByTestId('sync-now')).toBeDisabled()
      expect(screen.getByTestId('sync-auto-on')).toBeDisabled()
    })

    it('disables password input and save when syncUnavailable is true', () => {
      renderAndSwitchToData({
        sync: makeSyncMock({ ...FULLY_CONFIGURED, hasPassword: false, syncUnavailable: true }),
      })

      expect(screen.getByTestId('sync-password-input')).toBeDisabled()
      expect(screen.getByTestId('sync-password-save')).toBeDisabled()
    })

    it('calls retryRemoteCheck when retry button is clicked', async () => {
      const retryRemoteCheck = vi.fn()
      renderAndSwitchToData({
        sync: makeSyncMock({ ...FULLY_CONFIGURED, syncUnavailable: true, retryRemoteCheck }),
      })

      fireEvent.click(screen.getByTestId('sync-retry-btn'))
      expect(retryRemoteCheck).toHaveBeenCalledOnce()
    })
  })

  describe('sync password change', () => {
    it('warns to close Pipette on other PCs in the change form', () => {
      renderAndSwitchToData({ sync: makeSyncMock({ ...FULLY_CONFIGURED }) })
      fireEvent.click(screen.getByTestId('sync-password-change-btn'))
      expect(screen.getByTestId('sync-change-password-close-others')).toHaveTextContent('sync.passwordChange.closeOtherPcs')
    })

    it('replaces the password row with the change panel while a change is unfinished', async () => {
      mockPasswordChangeStatus.mockResolvedValue({ kind: 'inProgress', target: 'new', step: 'reencrypting', startedAt: 1 })
      renderAndSwitchToData({ sync: makeSyncMock({ ...FULLY_CONFIGURED }) })

      await waitFor(() => expect(screen.getByTestId('sync-password-change-panel')).toBeInTheDocument())
      expect(screen.queryByTestId('sync-password-set')).not.toBeInTheDocument()
      expect(mockPasswordChangeLockStatus).not.toHaveBeenCalled()
    })

    it('returns to the password row once Continue finishes the change', async () => {
      mockPasswordChangeStatus.mockResolvedValueOnce({ kind: 'inProgress', target: 'new', step: 'committing', startedAt: 1 })
      renderAndSwitchToData({ sync: makeSyncMock({ ...FULLY_CONFIGURED }) })
      await waitFor(() => expect(screen.getByTestId('sync-password-change-resume')).toBeInTheDocument())

      fireEvent.click(screen.getByTestId('sync-password-change-resume'))

      await waitFor(() => expect(screen.getByTestId('sync-password-set')).toBeInTheDocument())
      expect(mockPasswordChangeResume).toHaveBeenCalledTimes(1)
    })

    it('moves a failed change from the form to the panel', async () => {
      const sync = makeSyncMock({
        ...FULLY_CONFIGURED,
        changePassword: vi.fn().mockImplementation(async () => {
          mockPasswordChangeStatus.mockResolvedValue({ kind: 'inProgress', target: 'new', step: 'reencrypting', startedAt: 1 })
          return { success: false, error: 'sync.passwordChange.interrupted' }
        }),
      })
      renderAndSwitchToData({ sync })
      fireEvent.click(screen.getByTestId('sync-password-change-btn'))
      fireEvent.change(screen.getByTestId('sync-password-input'), { target: { value: 'NewStr0ng!Pass' } })
      await waitFor(() => expect(screen.getByTestId('sync-password-save')).not.toBeDisabled())
      fireEvent.click(screen.getByTestId('sync-password-save'))

      await waitFor(() => expect(screen.getByTestId('sync-password-change-panel')).toBeInTheDocument())
      expect(screen.getByTestId('sync-password-change-error')).toHaveTextContent('sync.passwordChange.interrupted')
      expect(screen.queryByTestId('sync-password-input')).not.toBeInTheDocument()
    })

    it('keeps an action error visible after the change panel closes', async () => {
      mockPasswordChangeStatus.mockResolvedValueOnce({ kind: 'inProgress', target: 'new', step: 'locking', startedAt: 1 })
      mockPasswordChangeResume.mockResolvedValue({ success: false, error: 'sync.passwordChange.notStarted' })
      renderAndSwitchToData({ sync: makeSyncMock({ ...FULLY_CONFIGURED }) })
      await waitFor(() => expect(screen.getByTestId('sync-password-change-resume')).toBeInTheDocument())

      fireEvent.click(screen.getByTestId('sync-password-change-resume'))

      await waitFor(() => expect(screen.getByTestId('sync-password-set')).toBeInTheDocument())
      expect(screen.getByTestId('sync-password-change-result-error')).toHaveTextContent('sync.passwordChange.notStarted')

      fireEvent.click(screen.getByTestId('sync-password-change-btn'))
      expect(screen.queryByTestId('sync-password-change-result-error')).not.toBeInTheDocument()
    })

    it("shows another PC's lock with a two-step release", async () => {
      mockPasswordChangeLockStatus.mockResolvedValueOnce({ startedAt: '2026-10-02T09:00:00.000Z', ownMachine: false })
      renderAndSwitchToData({ sync: makeSyncMock({ ...FULLY_CONFIGURED }) })

      await waitFor(() => expect(screen.getByTestId('sync-password-change-lock')).toBeInTheDocument())
      expect(screen.getByTestId('sync-password-set')).toBeInTheDocument()

      fireEvent.click(screen.getByTestId('sync-password-change-release'))
      expect(mockPasswordChangeReleaseLocks).not.toHaveBeenCalled()
      fireEvent.click(screen.getByTestId('sync-password-change-release-confirm'))

      await waitFor(() => expect(screen.queryByTestId('sync-password-change-lock')).not.toBeInTheDocument())
      expect(mockPasswordChangeReleaseLocks).toHaveBeenCalledTimes(1)
    })

    it('hides the lock while Drive needs a newer sync format', async () => {
      mockSyncFormatStatus.mockResolvedValueOnce({ required: 2, supported: 1, updateRequired: true })
      mockPasswordChangeLockStatus.mockResolvedValueOnce({ startedAt: '2026-10-02T09:00:00.000Z', ownMachine: false })
      renderAndSwitchToData({ sync: makeSyncMock({ ...FULLY_CONFIGURED }) })

      await waitFor(() => expect(mockPasswordChangeLockStatus).toHaveBeenCalled())
      await waitFor(() => expect(mockSyncFormatStatus).toHaveBeenCalled())
      await new Promise((resolve) => setTimeout(resolve, 0))
      expect(screen.queryByTestId('sync-password-change-lock')).not.toBeInTheDocument()
    })

    it('does not look up the lock while signed out', async () => {
      renderAndSwitchToData()
      await waitFor(() => expect(mockPasswordChangeStatus).toHaveBeenCalled())
      expect(mockPasswordChangeLockStatus).not.toHaveBeenCalled()
    })
  })

  describe('password changed on another PC', () => {
    const MISMATCH_RESULT = { status: 'error' as const, message: 'sync.passwordMismatch', timestamp: 1 }

    function mismatchSync(overrides?: Partial<UseSyncReturn>): UseSyncReturn {
      return makeSyncMock({ ...FULLY_CONFIGURED, lastSyncResult: MISMATCH_RESULT, ...overrides })
    }

    async function openReenterForm(): Promise<void> {
      await waitFor(() => expect(mockPasswordChangeStatus).toHaveBeenCalled())
      fireEvent.click(screen.getByTestId('sync-password-reenter-btn'))
    }

    it('offers to enter the new password after a sync reported a mismatch', () => {
      renderAndSwitchToData({ sync: mismatchSync() })

      expect(screen.getByTestId('sync-password-set')).toBeInTheDocument()
      expect(screen.getByTestId('sync-password-mismatch-warning')).toHaveTextContent('sync.reenterPasswordWarning')
      expect(screen.getByTestId('sync-password-reenter-btn')).toHaveTextContent('sync.reenterPassword')
    })

    it('offers it for a mismatch progress message', () => {
      renderAndSwitchToData({
        sync: makeSyncMock({ ...FULLY_CONFIGURED, progress: { direction: 'upload', status: 'error', message: 'sync.passwordMismatch' } }),
      })

      expect(screen.getByTestId('sync-password-reenter-btn')).toBeInTheDocument()
    })

    it('after Change Password stopped on a mismatch, shows only the form error, then offers it once the form is cancelled', async () => {
      const sync = makeSyncMock({
        ...FULLY_CONFIGURED,
        changePassword: vi.fn().mockResolvedValue({ success: false, error: 'sync.passwordMismatch' }),
      })
      renderAndSwitchToData({ sync })
      expect(screen.queryByTestId('sync-password-reenter-btn')).not.toBeInTheDocument()

      fireEvent.click(screen.getByTestId('sync-password-change-btn'))
      fireEvent.change(screen.getByTestId('sync-password-input'), { target: { value: 'NewStr0ng!Pass' } })
      await waitFor(() => expect(screen.getByTestId('sync-password-save')).not.toBeDisabled())
      fireEvent.click(screen.getByTestId('sync-password-save'))

      await waitFor(() => expect(screen.getByTestId('sync-password-error')).toHaveTextContent('sync.passwordMismatch'))
      expect(screen.queryByTestId('sync-password-mismatch')).not.toBeInTheDocument()

      fireEvent.click(screen.getByTestId('sync-password-reset-cancel'))
      expect(screen.getByTestId('sync-password-set')).toBeInTheDocument()
      expect(screen.getByTestId('sync-password-reenter-btn')).toBeInTheDocument()
    })

    it('is not shown in the Change Password form', () => {
      renderAndSwitchToData({ sync: mismatchSync() })

      fireEvent.click(screen.getByTestId('sync-password-change-btn'))

      expect(screen.getByTestId('sync-password-input')).toBeInTheDocument()
      expect(screen.queryByTestId('sync-password-mismatch')).not.toBeInTheDocument()
    })

    it('is not offered for another sync error', () => {
      renderAndSwitchToData({ sync: mismatchSync({ lastSyncResult: { ...MISMATCH_RESULT, message: 'sync.failed' } }) })

      expect(screen.queryByTestId('sync-password-mismatch')).not.toBeInTheDocument()
    })

    it('is not offered while an unfinished change panel is shown', async () => {
      mockPasswordChangeStatus.mockResolvedValue({ kind: 'inProgress', target: 'new', step: 'reencrypting', startedAt: 1 })
      renderAndSwitchToData({ sync: mismatchSync() })

      await waitFor(() => expect(screen.getByTestId('sync-password-change-panel')).toBeInTheDocument())
      expect(screen.queryByTestId('sync-password-reenter-btn')).not.toBeInTheDocument()
    })

    it('opens the password form with the existing-password hint and no strength meter; Cancel returns', async () => {
      const sync = mismatchSync({ validatePassword: vi.fn().mockResolvedValue({ score: 1, feedback: ['Add a number'] }) })
      renderAndSwitchToData({ sync })
      await openReenterForm()

      expect(screen.getByTestId('sync-existing-password-hint')).toHaveTextContent('sync.existingPasswordHint')
      expect(screen.queryByTestId('sync-change-password-info')).not.toBeInTheDocument()
      fireEvent.change(screen.getByTestId('sync-password-input'), { target: { value: 'weak' } })
      await waitFor(() => expect(sync.validatePassword).toHaveBeenCalledWith('weak'))
      expect(screen.queryByText('Add a number')).not.toBeInTheDocument()

      fireEvent.click(screen.getByTestId('sync-password-reset-cancel'))
      expect(screen.getByTestId('sync-password-set')).toBeInTheDocument()
      expect(screen.getByTestId('sync-password-reenter-btn')).toBeInTheDocument()
    })

    it('saves a weak password, hides the warning and syncs', async () => {
      const sync = mismatchSync({ validatePassword: vi.fn().mockResolvedValue({ score: 0, feedback: [] }) })
      const { rerender } = renderAndSwitchToData({ sync })
      await openReenterForm()

      fireEvent.change(screen.getByTestId('sync-password-input'), { target: { value: 'pw' } })
      await waitFor(() => expect(sync.validatePassword).toHaveBeenCalledWith('pw'))
      expect(screen.getByTestId('sync-password-save')).not.toBeDisabled()
      fireEvent.click(screen.getByTestId('sync-password-save'))

      await waitFor(() => expect(screen.getByTestId('sync-password-set')).toBeInTheDocument())
      expect(sync.replacePassword).toHaveBeenCalledWith('pw')
      expect(sync.changePassword).not.toHaveBeenCalled()
      expect(sync.setPassword).not.toHaveBeenCalled()
      expect(screen.queryByTestId('sync-password-mismatch')).not.toBeInTheDocument()
      await waitFor(() => expect(sync.syncNow).toHaveBeenCalledWith('download', 'favorites'))
      expect(sync.syncNow).toHaveBeenCalledWith('upload', 'favorites')

      // A new mismatch brings the warning back.
      rerender(<SettingsModal sync={{ ...sync, lastSyncResult: { ...MISMATCH_RESULT, timestamp: 2 } }} {...defaultProps} onClose={onClose} />)
      expect(screen.getByTestId('sync-password-reenter-btn')).toBeInTheDocument()
    })

    it('stays in the form with the error when the password does not match, and can retry', async () => {
      const replacePassword = vi.fn()
        .mockResolvedValueOnce({ success: false, error: 'sync.passwordMismatch' })
        .mockResolvedValueOnce({ success: true })
      const sync = mismatchSync({ replacePassword })
      renderAndSwitchToData({ sync })
      await openReenterForm()

      fireEvent.change(screen.getByTestId('sync-password-input'), { target: { value: 'typo' } })
      await waitFor(() => expect(screen.getByTestId('sync-password-save')).not.toBeDisabled())
      fireEvent.click(screen.getByTestId('sync-password-save'))

      await waitFor(() => expect(screen.getByTestId('sync-password-error')).toHaveTextContent('sync.passwordMismatch'))
      expect(screen.getByTestId('sync-password-input')).toBeInTheDocument()
      expect(sync.syncNow).not.toHaveBeenCalled()

      fireEvent.change(screen.getByTestId('sync-password-input'), { target: { value: 'right' } })
      await waitFor(() => expect(screen.getByTestId('sync-password-save')).not.toBeDisabled())
      fireEvent.click(screen.getByTestId('sync-password-save'))

      await waitFor(() => expect(screen.getByTestId('sync-password-set')).toBeInTheDocument())
      expect(replacePassword).toHaveBeenCalledTimes(2)
    })
  })
})
