// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { render, screen, fireEvent, waitFor, act } from '@testing-library/react'
import { DataModal } from '../DataModal'
import { resetDataNavCache } from '../data-modal/useDataNavTree'
import type { UseSyncReturn } from '../../hooks/useSync'
import { DEFAULT_APP_CONFIG } from '../../../shared/types/sync'
import type { SyncDataScanResult } from '../../../shared/types/sync'

/** Full `SyncDataScanResult` fixture — hoisted above `makeSyncMock` so
 *  every test in this file (not just the Cloud Data describe block)
 *  shares one shape instead of each hand-rolling its own partial
 *  literal. Overrides are typed against the real result type so a
 *  typo/renamed field fails typecheck instead of silently no-oping. */
function fullScanResult(overrides?: Partial<SyncDataScanResult>): SyncDataScanResult {
  return {
    keyboards: [],
    typingKeyboards: [],
    keyboardNames: {},
    favorites: [],
    i18nPacks: [],
    themePacks: [],
    keyLabels: false,
    typingTestTexts: false,
    hasI18nData: false,
    hasThemesData: false,
    undecryptable: [],
    ...overrides,
  }
}

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string) => key,
  }),
}))

const mockAppConfigReload = vi.fn().mockResolvedValue(undefined)
vi.mock('../../hooks/useAppConfig', () => ({
  useAppConfig: () => ({ reload: mockAppConfigReload }),
}))

vi.mock('../editors/ModalCloseButton', () => ({
  ModalCloseButton: ({ testid, onClick }: { testid: string; onClick: () => void }) => (
    <button data-testid={testid} onClick={onClick}>close</button>
  ),
}))

const mockFavoriteStoreList = vi.fn().mockResolvedValue({ success: true, entries: [] })
const mockFavoriteStoreRename = vi.fn().mockResolvedValue({ success: true })
const mockFavoriteStoreDelete = vi.fn().mockResolvedValue({ success: true })
const mockFavoriteStoreExport = vi.fn().mockResolvedValue({ success: true })
const mockFavoriteStoreImport = vi.fn().mockResolvedValue({ success: true, imported: 1, skipped: 0 })
const mockOpenExternal = vi.fn().mockResolvedValue(undefined)
const mockListStoredKeyboards = vi.fn().mockResolvedValue([])
const mockResetKeyboardData = vi.fn().mockResolvedValue({ success: true })
const mockResetLocalTargets = vi.fn().mockResolvedValue({ success: true })
const mockExportLocalData = vi.fn().mockResolvedValue({ success: true })
const mockImportLocalData = vi.fn().mockResolvedValue({ success: true })
const mockTypingAnalyticsListKeyboards = vi.fn().mockResolvedValue([])
const mockTypingAnalyticsListItems = vi.fn().mockResolvedValue([])
const mockTypingAnalyticsListItemsLocal = vi.fn().mockResolvedValue([])
const mockTypingAnalyticsListItemsForHash = vi.fn().mockResolvedValue([])
const mockTypingAnalyticsListIntervalItems = vi.fn().mockResolvedValue([])
const mockTypingAnalyticsListIntervalItemsLocal = vi.fn().mockResolvedValue([])
const mockTypingAnalyticsListActivityGrid = vi.fn().mockResolvedValue([])
const mockTypingAnalyticsListActivityGridLocal = vi.fn().mockResolvedValue([])
const mockTypingAnalyticsListMinuteStats = vi.fn().mockResolvedValue([])
const mockTypingAnalyticsListMinuteStatsLocal = vi.fn().mockResolvedValue([])
const mockTypingAnalyticsSaveKeymapSnapshot = vi.fn().mockResolvedValue({ saved: false, savedAt: null })
const mockTypingAnalyticsGetKeymapSnapshotForRange = vi.fn().mockResolvedValue(null)
const mockTypingAnalyticsListRemoteHashes = vi.fn().mockResolvedValue([])
const mockTypingAnalyticsListLocalDeviceDays = vi.fn().mockResolvedValue([])
const mockTypingAnalyticsListRemoteCloudHashes = vi.fn().mockResolvedValue([])
const mockTypingAnalyticsListRemoteCloudDays = vi.fn().mockResolvedValue([])
const mockTypingAnalyticsFetchRemoteDay = vi.fn().mockResolvedValue(true)
const mockTypingAnalyticsDeleteDeviceData = vi.fn().mockResolvedValue({ success: true })
const mockTypingAnalyticsExport = vi.fn().mockResolvedValue({ written: 0, cancelled: true })
const mockTypingAnalyticsImport = vi.fn().mockResolvedValue({ success: true, result: { imported: 0, rejections: [] }, cancelled: true })
const mockTypingAnalyticsDeleteItems = vi.fn().mockResolvedValue({ success: true })
const mockTypingAnalyticsDeleteAll = vi.fn().mockResolvedValue({ success: true })
const mockSyncScanRemote = vi.fn().mockResolvedValue(fullScanResult())

Object.defineProperty(window, 'vialAPI', {
  value: {
    favoriteStoreList: mockFavoriteStoreList,
    favoriteStoreRename: mockFavoriteStoreRename,
    favoriteStoreDelete: mockFavoriteStoreDelete,
    favoriteStoreExport: mockFavoriteStoreExport,
    favoriteStoreImport: mockFavoriteStoreImport,
    openExternal: mockOpenExternal,
    listStoredKeyboards: mockListStoredKeyboards,
    resetKeyboardData: mockResetKeyboardData,
    resetLocalTargets: mockResetLocalTargets,
    exportLocalData: mockExportLocalData,
    importLocalData: mockImportLocalData,
    typingAnalyticsListKeyboards: mockTypingAnalyticsListKeyboards,
    typingAnalyticsListItems: mockTypingAnalyticsListItems,
    typingAnalyticsListItemsLocal: mockTypingAnalyticsListItemsLocal,
    typingAnalyticsListItemsForHash: mockTypingAnalyticsListItemsForHash,
    typingAnalyticsListIntervalItems: mockTypingAnalyticsListIntervalItems,
    typingAnalyticsListIntervalItemsLocal: mockTypingAnalyticsListIntervalItemsLocal,
    typingAnalyticsListActivityGrid: mockTypingAnalyticsListActivityGrid,
    typingAnalyticsListActivityGridLocal: mockTypingAnalyticsListActivityGridLocal,
    typingAnalyticsListMinuteStats: mockTypingAnalyticsListMinuteStats,
    typingAnalyticsListMinuteStatsLocal: mockTypingAnalyticsListMinuteStatsLocal,
    typingAnalyticsSaveKeymapSnapshot: mockTypingAnalyticsSaveKeymapSnapshot,
    typingAnalyticsGetKeymapSnapshotForRange: mockTypingAnalyticsGetKeymapSnapshotForRange,
    typingAnalyticsListRemoteHashes: mockTypingAnalyticsListRemoteHashes,
    typingAnalyticsListLocalDeviceDays: mockTypingAnalyticsListLocalDeviceDays,
    typingAnalyticsListRemoteCloudHashes: mockTypingAnalyticsListRemoteCloudHashes,
    typingAnalyticsListRemoteCloudDays: mockTypingAnalyticsListRemoteCloudDays,
    typingAnalyticsFetchRemoteDay: mockTypingAnalyticsFetchRemoteDay,
    typingAnalyticsDeleteDeviceData: mockTypingAnalyticsDeleteDeviceData,
    typingAnalyticsExport: mockTypingAnalyticsExport,
    typingAnalyticsImport: mockTypingAnalyticsImport,
    typingAnalyticsDeleteItems: mockTypingAnalyticsDeleteItems,
    typingAnalyticsDeleteAll: mockTypingAnalyticsDeleteAll,
    syncScanRemote: mockSyncScanRemote,
  },
  writable: true,
})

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

function makeProps(overrides?: Partial<Parameters<typeof DataModal>[0]>) {
  return {
    onClose: vi.fn(),
    sync: makeSyncMock(),
    hubEnabled: false,
    hubAuthenticated: false,
    hubPosts: [] as { id: string; title: string; keyboard_name: string; created_at: string }[],
    onHubRename: vi.fn().mockResolvedValue(undefined),
    onHubDelete: vi.fn().mockResolvedValue(undefined),
    ...overrides,
  }
}

describe('DataModal', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    mockListStoredKeyboards.mockResolvedValue([])
    mockTypingAnalyticsListKeyboards.mockResolvedValue([])
    mockTypingAnalyticsListItems.mockResolvedValue([])
    mockTypingAnalyticsListItemsLocal.mockResolvedValue([])
    mockTypingAnalyticsListItemsForHash.mockResolvedValue([])
    mockTypingAnalyticsListIntervalItems.mockResolvedValue([])
    mockTypingAnalyticsListIntervalItemsLocal.mockResolvedValue([])
    mockTypingAnalyticsListActivityGrid.mockResolvedValue([])
    mockTypingAnalyticsListActivityGridLocal.mockResolvedValue([])
    mockTypingAnalyticsListMinuteStats.mockResolvedValue([])
    mockTypingAnalyticsListMinuteStatsLocal.mockResolvedValue([])
    mockTypingAnalyticsSaveKeymapSnapshot.mockResolvedValue({ saved: false, savedAt: null })
    mockTypingAnalyticsGetKeymapSnapshotForRange.mockResolvedValue(null)
    mockTypingAnalyticsListRemoteHashes.mockResolvedValue([])
    mockTypingAnalyticsListLocalDeviceDays.mockResolvedValue([])
    mockTypingAnalyticsListRemoteCloudHashes.mockResolvedValue([])
    mockTypingAnalyticsListRemoteCloudDays.mockResolvedValue([])
    mockTypingAnalyticsFetchRemoteDay.mockResolvedValue(true)
    mockTypingAnalyticsDeleteDeviceData.mockResolvedValue({ success: true })
    mockTypingAnalyticsExport.mockResolvedValue({ written: 0, cancelled: true })
    mockTypingAnalyticsImport.mockResolvedValue({ success: true, result: { imported: 0, rejections: [] }, cancelled: true })
    mockTypingAnalyticsDeleteItems.mockResolvedValue({ success: true })
    mockTypingAnalyticsDeleteAll.mockResolvedValue({ success: true })
    mockSyncScanRemote.mockResolvedValue(fullScanResult())
    resetDataNavCache()
  })

  describe('navigation', () => {
    it('renders tree with Local, Sync, and conditionally Hub', () => {
      render(<DataModal {...makeProps()} />)

      expect(screen.getByTestId('data-nav-tree')).toBeInTheDocument()
      expect(screen.getByTestId('nav-local')).toBeInTheDocument()
      expect(screen.getByTestId('nav-sync')).toBeInTheDocument()

      // Expand Local to see children
      fireEvent.click(screen.getByTestId('nav-local'))
      expect(screen.getByTestId('nav-local-keyboards')).toBeInTheDocument()
      expect(screen.getByTestId('nav-local-application')).toBeInTheDocument()

      // Hub should not appear when not enabled
      expect(screen.queryByTestId('nav-cloud-hub')).not.toBeInTheDocument()
    })

    it('renders Hub node when hub is enabled and authenticated', () => {
      render(<DataModal {...makeProps({ hubEnabled: true, hubAuthenticated: true })} />)

      expect(screen.getByTestId('nav-cloud-hub')).toBeInTheDocument()
    })

    it('does not show Hub node when hub is enabled but not authenticated', () => {
      render(<DataModal {...makeProps({ hubEnabled: true })} />)

      expect(screen.queryByTestId('nav-cloud-hub')).not.toBeInTheDocument()
      expect(screen.getByTestId('nav-sync')).toBeInTheDocument()
    })

    it('shows favorite type nodes when Favorites branch is expanded', () => {
      render(<DataModal {...makeProps()} />)

      // Expand Local, then Favorites
      fireEvent.click(screen.getByTestId('nav-local'))
      fireEvent.click(screen.getByTestId('nav-local-favorites'))

      expect(screen.getByTestId('nav-fav-tapDance')).toBeInTheDocument()
      expect(screen.getByTestId('nav-fav-macro')).toBeInTheDocument()
      expect(screen.getByTestId('nav-fav-combo')).toBeInTheDocument()
      expect(screen.getByTestId('nav-fav-keyOverride')).toBeInTheDocument()
      expect(screen.getByTestId('nav-fav-altRepeatKey')).toBeInTheDocument()
    })
  })

  describe('modal controls', () => {
    it('calls onClose when backdrop is clicked', () => {
      const onClose = vi.fn()
      render(<DataModal {...makeProps({ onClose })} />)

      fireEvent.click(screen.getByTestId('data-modal-backdrop'))
      expect(onClose).toHaveBeenCalledOnce()
    })

    it('does not call onClose when modal content is clicked', () => {
      const onClose = vi.fn()
      render(<DataModal {...makeProps({ onClose })} />)

      fireEvent.click(screen.getByTestId('data-modal'))
      expect(onClose).not.toHaveBeenCalled()
    })

    it('calls onClose when close button is clicked', () => {
      const onClose = vi.fn()
      render(<DataModal {...makeProps({ onClose })} />)

      fireEvent.click(screen.getByTestId('data-modal-close'))
      expect(onClose).toHaveBeenCalledOnce()
    })
  })

  describe('favorite tab content', () => {
    function navigateToFav() {
      fireEvent.click(screen.getByTestId('nav-local'))
      fireEvent.click(screen.getByTestId('nav-local-favorites'))
      fireEvent.click(screen.getByTestId('nav-fav-tapDance'))
    }

    it('shows empty state when no entries exist', async () => {
      render(<DataModal {...makeProps()} />)
      navigateToFav()

      await waitFor(() => {
        expect(screen.getByTestId('data-modal-fav-empty')).toBeInTheDocument()
      })
    })

    it('shows entries when they exist', async () => {
      mockFavoriteStoreList.mockResolvedValueOnce({
        success: true,
        entries: [
          { id: 'e1', label: 'My Tap Dance', savedAt: Date.now() },
          { id: 'e2', label: 'Another TD', savedAt: Date.now() },
        ],
      })

      render(<DataModal {...makeProps()} />)
      navigateToFav()

      await waitFor(() => {
        expect(screen.getByTestId('data-modal-fav-list')).toBeInTheDocument()
      })
      expect(screen.getAllByTestId('data-modal-fav-entry')).toHaveLength(2)
    })

    it('shows import and export buttons', async () => {
      render(<DataModal {...makeProps()} />)
      navigateToFav()

      await waitFor(() => {
        expect(screen.getByTestId('data-modal-fav-import-btn')).toBeInTheDocument()
        expect(screen.getByTestId('data-modal-fav-export-all-btn')).toBeInTheDocument()
      })
    })

    it('enters rename mode when label is clicked', async () => {
      mockFavoriteStoreList.mockResolvedValueOnce({
        success: true,
        entries: [{ id: 'e1', label: 'Entry 1', savedAt: Date.now() }],
      })

      render(<DataModal {...makeProps()} />)
      navigateToFav()

      await waitFor(() => {
        expect(screen.getByTestId('data-modal-fav-list')).toBeInTheDocument()
      })

      fireEvent.click(screen.getByTestId('data-modal-fav-entry-label'))
      expect(screen.getByTestId('data-modal-fav-rename-input')).toBeInTheDocument()
    })

    it('commits rename on blur (clicking outside)', async () => {
      mockFavoriteStoreList.mockResolvedValueOnce({
        success: true,
        entries: [{ id: 'e1', label: 'Entry 1', savedAt: Date.now() }],
      })

      render(<DataModal {...makeProps()} />)
      navigateToFav()
      await waitFor(() => {
        expect(screen.getByTestId('data-modal-fav-list')).toBeInTheDocument()
      })

      fireEvent.click(screen.getByTestId('data-modal-fav-entry-label'))
      const input = screen.getByTestId('data-modal-fav-rename-input')
      fireEvent.change(input, { target: { value: 'Changed' } })
      fireEvent.blur(input)

      expect(screen.queryByTestId('data-modal-fav-rename-input')).not.toBeInTheDocument()
      expect(mockFavoriteStoreRename).toHaveBeenCalledWith('tapDance', 'e1', 'Changed')
    })

    it('cancels rename on Escape', async () => {
      mockFavoriteStoreList.mockResolvedValueOnce({
        success: true,
        entries: [{ id: 'e1', label: 'Entry 1', savedAt: Date.now() }],
      })

      render(<DataModal {...makeProps()} />)
      navigateToFav()
      await waitFor(() => {
        expect(screen.getByTestId('data-modal-fav-list')).toBeInTheDocument()
      })

      fireEvent.click(screen.getByTestId('data-modal-fav-entry-label'))
      const input = screen.getByTestId('data-modal-fav-rename-input')
      fireEvent.change(input, { target: { value: 'Changed' } })
      fireEvent.keyDown(input, { key: 'Escape' })

      expect(screen.queryByTestId('data-modal-fav-rename-input')).not.toBeInTheDocument()
      expect(mockFavoriteStoreRename).not.toHaveBeenCalled()
    })

    describe('confirm flash', () => {
      afterEach(() => {
        vi.useRealTimers()
        vi.restoreAllMocks()
      })

      it('shows confirm flash on card after Enter rename', async () => {
        vi.useFakeTimers()
        mockListStoredKeyboards.mockResolvedValue([])
        mockFavoriteStoreList.mockResolvedValueOnce({
          success: true,
          entries: [{ id: 'e1', label: 'Entry 1', savedAt: Date.now() }],
        })
        mockFavoriteStoreRename.mockResolvedValueOnce({ success: true })

        render(<DataModal {...makeProps()} />)
        navigateToFav()
        await vi.waitFor(() => {
          expect(screen.getByTestId('data-modal-fav-list')).toBeInTheDocument()
        })

        fireEvent.click(screen.getByTestId('data-modal-fav-entry-label'))
        const input = screen.getByTestId('data-modal-fav-rename-input')
        fireEvent.change(input, { target: { value: 'New Name' } })
        fireEvent.keyDown(input, { key: 'Enter' })

        act(() => { vi.advanceTimersByTime(0) })

        const card = screen.getByTestId('data-modal-fav-entry')
        expect(card.className).toContain('confirm-flash')

        act(() => { vi.advanceTimersByTime(1200) })
        expect(card.className).not.toContain('confirm-flash')
      })

      it('does not flash when Enter is pressed without changes', async () => {
        vi.useFakeTimers()
        mockListStoredKeyboards.mockResolvedValue([])
        mockFavoriteStoreList.mockResolvedValueOnce({
          success: true,
          entries: [{ id: 'e1', label: 'Entry 1', savedAt: Date.now() }],
        })

        render(<DataModal {...makeProps()} />)
        navigateToFav()
        await vi.waitFor(() => {
          expect(screen.getByTestId('data-modal-fav-list')).toBeInTheDocument()
        })

        fireEvent.click(screen.getByTestId('data-modal-fav-entry-label'))
        const input = screen.getByTestId('data-modal-fav-rename-input')
        fireEvent.keyDown(input, { key: 'Enter' })

        act(() => { vi.advanceTimersByTime(0) })

        expect(mockFavoriteStoreRename).not.toHaveBeenCalled()
        const card = screen.getByTestId('data-modal-fav-entry')
        expect(card.className).not.toContain('confirm-flash')
      })
    })

    it('shows delete confirmation when delete button is clicked', async () => {
      mockFavoriteStoreList.mockResolvedValueOnce({
        success: true,
        entries: [{ id: 'e1', label: 'Entry 1', savedAt: Date.now() }],
      })

      render(<DataModal {...makeProps()} />)
      navigateToFav()

      await waitFor(() => {
        expect(screen.getByTestId('data-modal-fav-list')).toBeInTheDocument()
      })

      fireEvent.click(screen.getByTestId('data-modal-fav-delete-btn'))
      expect(screen.getByTestId('data-modal-fav-delete-confirm')).toBeInTheDocument()
      expect(screen.getByTestId('data-modal-fav-delete-cancel')).toBeInTheDocument()
    })

    it('calls onFavRenameOnHub after renaming an entry with hubPostId', async () => {
      const onFavRenameOnHub = vi.fn()
      mockFavoriteStoreList.mockResolvedValueOnce({
        success: true,
        entries: [{ id: 'e1', label: 'Entry 1', savedAt: Date.now(), hubPostId: 'hub-post-42' }],
      })
      mockFavoriteStoreRename.mockResolvedValueOnce({ success: true })
      // After rename, refreshEntries is called
      mockFavoriteStoreList.mockResolvedValueOnce({
        success: true,
        entries: [{ id: 'e1', label: 'New Hub Name', savedAt: Date.now(), hubPostId: 'hub-post-42' }],
      })

      render(<DataModal {...makeProps({ onFavRenameOnHub })} />)
      navigateToFav()
      await waitFor(() => {
        expect(screen.getByTestId('data-modal-fav-list')).toBeInTheDocument()
      })

      fireEvent.click(screen.getByTestId('data-modal-fav-entry-label'))
      const input = screen.getByTestId('data-modal-fav-rename-input')
      fireEvent.change(input, { target: { value: 'New Hub Name' } })
      fireEvent.keyDown(input, { key: 'Enter' })

      await waitFor(() => {
        expect(onFavRenameOnHub).toHaveBeenCalledWith('e1', 'hub-post-42', 'New Hub Name')
      })
    })

    it('does not call onFavRenameOnHub when entry has no hubPostId', async () => {
      const onFavRenameOnHub = vi.fn()
      mockFavoriteStoreList.mockResolvedValueOnce({
        success: true,
        entries: [{ id: 'e1', label: 'Entry 1', savedAt: Date.now() }],
      })
      mockFavoriteStoreRename.mockResolvedValueOnce({ success: true })
      // After rename, refreshEntries is called
      mockFavoriteStoreList.mockResolvedValueOnce({
        success: true,
        entries: [{ id: 'e1', label: 'Renamed', savedAt: Date.now() }],
      })

      render(<DataModal {...makeProps({ onFavRenameOnHub })} />)
      navigateToFav()
      await waitFor(() => {
        expect(screen.getByTestId('data-modal-fav-list')).toBeInTheDocument()
      })

      fireEvent.click(screen.getByTestId('data-modal-fav-entry-label'))
      const input = screen.getByTestId('data-modal-fav-rename-input')
      fireEvent.change(input, { target: { value: 'Renamed' } })
      fireEvent.keyDown(input, { key: 'Enter' })

      await waitFor(() => {
        expect(mockFavoriteStoreRename).toHaveBeenCalledWith('tapDance', 'e1', 'Renamed')
      })
      expect(onFavRenameOnHub).not.toHaveBeenCalled()
    })
  })

  describe('hub post content', () => {
    const HUB_PROPS = { hubEnabled: true, hubAuthenticated: true } as const

    function navigateToHubKeyboard(keyboardName: string) {
      fireEvent.click(screen.getByTestId('nav-cloud-hub'))
      fireEvent.click(screen.getByTestId('nav-hub-keyboards'))
      fireEvent.click(screen.getByTestId(`nav-hub-kb-${keyboardName}`))
    }

    it('shows no posts message when authenticated with no posts', () => {
      render(<DataModal {...makeProps(HUB_PROPS)} />)

      fireEvent.click(screen.getByTestId('nav-cloud-hub'))
      expect(screen.getByTestId('nav-hub-empty')).toBeInTheDocument()
    })

    it('renders post list when authenticated with posts', () => {
      const posts = [
        { id: 'p1', title: 'My Layout 1', keyboard_name: 'BoardA', created_at: '2025-01-15T10:30:00Z' },
        { id: 'p2', title: 'My Layout 2', keyboard_name: 'BoardB', created_at: '2025-02-20T14:00:00Z' },
      ]
      render(<DataModal {...makeProps({ ...HUB_PROPS, hubPosts: posts })} />)

      navigateToHubKeyboard('BoardA')

      expect(screen.getByTestId('hub-post-p1')).toBeInTheDocument()
      expect(screen.getByTestId('hub-post-p1')).toHaveTextContent('My Layout 1')
      // p2 is under BoardB, so it should NOT be visible when navigated to BoardA
      expect(screen.queryByTestId('hub-post-p2')).not.toBeInTheDocument()
    })

    it('enters rename mode and submits on Enter', async () => {
      const onHubRename = vi.fn().mockResolvedValue(undefined)
      const posts = [{ id: 'p1', title: 'My Layout', keyboard_name: 'TestBoard', created_at: '2025-01-15T10:30:00Z' }]
      render(<DataModal {...makeProps({ ...HUB_PROPS, hubPosts: posts, onHubRename })} />)

      navigateToHubKeyboard('TestBoard')
      fireEvent.click(screen.getByTestId('hub-title-p1'))

      const input = screen.getByTestId('hub-rename-input-p1')
      expect(input).toHaveValue('My Layout')
      fireEvent.change(input, { target: { value: 'New Name' } })
      fireEvent.keyDown(input, { key: 'Enter' })

      await waitFor(() => {
        expect(onHubRename).toHaveBeenCalledWith('p1', 'New Name')
      })
    })

    it('cancels rename on Escape', () => {
      const posts = [{ id: 'p1', title: 'My Layout', keyboard_name: 'TestBoard', created_at: '2025-01-15T10:30:00Z' }]
      render(<DataModal {...makeProps({ ...HUB_PROPS, hubPosts: posts })} />)

      navigateToHubKeyboard('TestBoard')
      fireEvent.click(screen.getByTestId('hub-title-p1'))
      expect(screen.getByTestId('hub-rename-input-p1')).toBeInTheDocument()

      fireEvent.keyDown(screen.getByTestId('hub-rename-input-p1'), { key: 'Escape' })
      expect(screen.queryByTestId('hub-rename-input-p1')).not.toBeInTheDocument()
    })

    it('commits hub post rename on blur', () => {
      const onHubRename = vi.fn().mockResolvedValue(undefined)
      const posts = [{ id: 'p1', title: 'My Layout', keyboard_name: 'TestBoard', created_at: '2025-01-15T10:30:00Z' }]
      render(<DataModal {...makeProps({ ...HUB_PROPS, hubPosts: posts, onHubRename })} />)

      navigateToHubKeyboard('TestBoard')
      fireEvent.click(screen.getByTestId('hub-title-p1'))
      const input = screen.getByTestId('hub-rename-input-p1')
      fireEvent.change(input, { target: { value: 'Changed Title' } })
      fireEvent.blur(input)

      expect(screen.queryByTestId('hub-rename-input-p1')).not.toBeInTheDocument()
      expect(onHubRename).toHaveBeenCalledWith('p1', 'Changed Title')
    })

    describe('hub post confirm flash', () => {
      afterEach(() => {
        vi.useRealTimers()
        vi.restoreAllMocks()
      })

      it('shows confirm flash after hub post Enter rename', async () => {
        vi.useFakeTimers()
        const onHubRename = vi.fn().mockResolvedValue(undefined)
        const posts = [{ id: 'p1', title: 'My Layout', keyboard_name: 'TestBoard', created_at: '2025-01-15T10:30:00Z' }]
        render(<DataModal {...makeProps({ ...HUB_PROPS, hubPosts: posts, onHubRename })} />)

        navigateToHubKeyboard('TestBoard')
        fireEvent.click(screen.getByTestId('hub-title-p1'))
        const input = screen.getByTestId('hub-rename-input-p1')
        fireEvent.change(input, { target: { value: 'New Title' } })
        fireEvent.keyDown(input, { key: 'Enter' })

        // Flush the async handleSubmitRename (awaits onRename)
        await act(async () => {})

        // Flash class should NOT be present before deferred tick fires
        const postEl = screen.getByTestId('hub-post-p1')
        expect(postEl.querySelector('.confirm-flash')).toBeNull()

        act(() => { vi.advanceTimersByTime(0) })

        const titleSpan = postEl.querySelector('.confirm-flash')
        expect(titleSpan).not.toBeNull()

        act(() => { vi.advanceTimersByTime(1200) })
        expect(postEl.querySelector('.confirm-flash')).toBeNull()
      })

      it('does not flash hub post when Enter is pressed without changes', () => {
        vi.useFakeTimers()
        const onHubRename = vi.fn().mockResolvedValue(undefined)
        const posts = [{ id: 'p1', title: 'My Layout', keyboard_name: 'TestBoard', created_at: '2025-01-15T10:30:00Z' }]
        render(<DataModal {...makeProps({ ...HUB_PROPS, hubPosts: posts, onHubRename })} />)

        navigateToHubKeyboard('TestBoard')
        fireEvent.click(screen.getByTestId('hub-title-p1'))
        const input = screen.getByTestId('hub-rename-input-p1')
        fireEvent.keyDown(input, { key: 'Enter' })

        act(() => { vi.advanceTimersByTime(0) })

        expect(onHubRename).not.toHaveBeenCalled()
        const postEl = screen.getByTestId('hub-post-p1')
        expect(postEl.querySelector('.confirm-flash')).toBeNull()
      })
    })

    it('shows error when rename fails', async () => {
      const onHubRename = vi.fn().mockRejectedValue(new Error('Rename failed'))
      const posts = [{ id: 'p1', title: 'My Layout', keyboard_name: 'TestBoard', created_at: '2025-01-15T10:30:00Z' }]
      render(<DataModal {...makeProps({ ...HUB_PROPS, hubPosts: posts, onHubRename })} />)

      navigateToHubKeyboard('TestBoard')
      fireEvent.click(screen.getByTestId('hub-title-p1'))
      const input = screen.getByTestId('hub-rename-input-p1')
      fireEvent.change(input, { target: { value: 'New Name' } })
      fireEvent.keyDown(input, { key: 'Enter' })

      await waitFor(() => {
        expect(screen.getByTestId('hub-error-p1')).toHaveTextContent('hub.renameFailed')
      })
    })

    it('shows delete confirmation and calls onHubDelete when confirmed', async () => {
      const onHubDelete = vi.fn().mockResolvedValue(undefined)
      const posts = [{ id: 'p1', title: 'My Layout', keyboard_name: 'TestBoard', created_at: '2025-01-15T10:30:00Z' }]
      render(<DataModal {...makeProps({ ...HUB_PROPS, hubPosts: posts, onHubDelete })} />)

      navigateToHubKeyboard('TestBoard')
      fireEvent.click(screen.getByTestId('hub-delete-p1'))
      expect(screen.getByTestId('hub-confirm-delete-p1')).toBeInTheDocument()

      fireEvent.click(screen.getByTestId('hub-confirm-delete-p1'))
      await waitFor(() => {
        expect(onHubDelete).toHaveBeenCalledWith('p1')
      })
    })

    it('cancels delete confirmation', () => {
      const onHubDelete = vi.fn()
      const posts = [{ id: 'p1', title: 'My Layout', keyboard_name: 'TestBoard', created_at: '2025-01-15T10:30:00Z' }]
      render(<DataModal {...makeProps({ ...HUB_PROPS, hubPosts: posts, onHubDelete })} />)

      navigateToHubKeyboard('TestBoard')
      fireEvent.click(screen.getByTestId('hub-delete-p1'))
      fireEvent.click(screen.getByTestId('hub-cancel-delete-p1'))

      expect(screen.queryByTestId('hub-confirm-delete-p1')).not.toBeInTheDocument()
      expect(onHubDelete).not.toHaveBeenCalled()
    })

    it('shows error when delete fails', async () => {
      const onHubDelete = vi.fn().mockRejectedValue(new Error('Delete failed'))
      const posts = [{ id: 'p1', title: 'My Layout', keyboard_name: 'TestBoard', created_at: '2025-01-15T10:30:00Z' }]
      render(<DataModal {...makeProps({ ...HUB_PROPS, hubPosts: posts, onHubDelete })} />)

      navigateToHubKeyboard('TestBoard')
      fireEvent.click(screen.getByTestId('hub-delete-p1'))
      fireEvent.click(screen.getByTestId('hub-confirm-delete-p1'))

      await waitFor(() => {
        expect(screen.getByTestId('hub-error-p1')).toHaveTextContent('hub.deleteFailed')
      })
    })

    it('shows open in browser button when hubOrigin is provided', () => {
      const posts = [{ id: 'p1', title: 'My Layout', keyboard_name: 'TestBoard', created_at: '2025-01-15T10:30:00Z' }]
      render(<DataModal {...makeProps({ ...HUB_PROPS, hubPosts: posts, hubOrigin: 'https://hub.example.com' })} />)

      navigateToHubKeyboard('TestBoard')
      expect(screen.getByTestId('hub-open-p1')).toBeInTheDocument()
    })

    it('does not show open in browser button when hubOrigin is undefined', () => {
      const posts = [{ id: 'p1', title: 'My Layout', keyboard_name: 'TestBoard', created_at: '2025-01-15T10:30:00Z' }]
      render(<DataModal {...makeProps({ ...HUB_PROPS, hubPosts: posts })} />)

      navigateToHubKeyboard('TestBoard')
      expect(screen.queryByTestId('hub-open-p1')).not.toBeInTheDocument()
    })

    it('calls openExternal with correct URL when open button is clicked', () => {
      const posts = [{ id: 'p1', title: 'My Layout', keyboard_name: 'TestBoard', created_at: '2025-01-15T10:30:00Z' }]
      render(<DataModal {...makeProps({ ...HUB_PROPS, hubPosts: posts, hubOrigin: 'https://hub.example.com' })} />)

      navigateToHubKeyboard('TestBoard')
      fireEvent.click(screen.getByTestId('hub-open-p1'))

      expect(mockOpenExternal).toHaveBeenCalledWith('https://hub.example.com/post/p1')
    })

  })

  describe('application content', () => {
    beforeEach(() => {
      mockListStoredKeyboards.mockResolvedValue([])
    })

    function renderAndSwitchToApplication(overrides?: Partial<Parameters<typeof DataModal>[0]>) {
      const result = render(<DataModal {...makeProps(overrides)} />)
      fireEvent.click(screen.getByTestId('nav-local'))
      fireEvent.click(screen.getByTestId('nav-local-application'))
      return result
    }

    it('renders application content', () => {
      renderAndSwitchToApplication()
      expect(screen.getByTestId('local-tab-content')).toBeInTheDocument()
    })

    it('renders import and export buttons', () => {
      renderAndSwitchToApplication()
      expect(screen.getByTestId('local-data-import')).toBeInTheDocument()
      expect(screen.getByTestId('local-data-export')).toBeInTheDocument()
    })

    it('shows the raw error message under the failed label when import fails', async () => {
      mockImportLocalData.mockResolvedValueOnce({ success: false, error: 'Corrupted index: /tmp/foo/index.json' })
      renderAndSwitchToApplication()

      fireEvent.click(screen.getByTestId('local-data-import'))

      await waitFor(() => {
        expect(screen.getByTestId('local-data-import-result')).toHaveTextContent('sync.importFailed')
      })
      expect(screen.getByTestId('local-data-import-error')).toHaveTextContent('Corrupted index: /tmp/foo/index.json')
    })

    it('does not render an error detail on a successful import', async () => {
      mockImportLocalData.mockResolvedValueOnce({ success: true })
      renderAndSwitchToApplication()

      fireEvent.click(screen.getByTestId('local-data-import'))

      await waitFor(() => {
        expect(screen.getByTestId('local-data-import-result')).toHaveTextContent('sync.importComplete')
      })
      expect(screen.queryByTestId('local-data-import-error')).not.toBeInTheDocument()
    })

    it('shows the raw error message under the failed label when export fails', async () => {
      mockExportLocalData.mockResolvedValueOnce({ success: false, error: 'Permission denied (os error 13)' })
      renderAndSwitchToApplication()

      fireEvent.click(screen.getByTestId('local-data-export'))

      await waitFor(() => {
        expect(screen.getByTestId('local-data-import-result')).toHaveTextContent('analyze.export.failed')
      })
      expect(screen.getByTestId('local-data-import-error')).toHaveTextContent('Permission denied (os error 13)')
    })

    it('keeps the reset confirmation open and shows the error when resetting application settings fails', async () => {
      mockResetLocalTargets.mockResolvedValueOnce({ success: false, error: 'EACCES: sync-pending.json' })
      const sync = makeSyncMock()
      renderAndSwitchToApplication({ sync })

      fireEvent.click(screen.getByTestId('app-reset-btn'))
      fireEvent.click(screen.getByTestId('app-reset-confirm'))

      await waitFor(() => {
        expect(screen.getByTestId('app-settings-reset-error')).toHaveTextContent('EACCES: sync-pending.json')
      })
      expect(mockResetLocalTargets).toHaveBeenCalledWith({ keyboards: false, favorites: false, appSettings: true })
      expect(screen.getByTestId('app-reset-confirm')).toBeInTheDocument()
      expect(mockAppConfigReload).not.toHaveBeenCalled()
      expect(sync.resetAfterAppSettings).not.toHaveBeenCalled()

      fireEvent.click(screen.getByTestId('app-reset-cancel'))
      expect(screen.queryByTestId('app-settings-reset-error')).not.toBeInTheDocument()
    })

    it('closes the reset confirmation without an error when resetting application settings succeeds', async () => {
      mockResetLocalTargets.mockResolvedValueOnce({ success: true })
      renderAndSwitchToApplication()

      fireEvent.click(screen.getByTestId('app-reset-btn'))
      fireEvent.click(screen.getByTestId('app-reset-confirm'))

      await waitFor(() => {
        expect(screen.getByTestId('app-reset-btn')).toBeInTheDocument()
      })
      expect(screen.queryByTestId('app-settings-reset-error')).not.toBeInTheDocument()
    })

    it('reads the app config and the sync status again when resetting application settings succeeds', async () => {
      mockResetLocalTargets.mockResolvedValueOnce({ success: true })
      const sync = makeSyncMock()
      renderAndSwitchToApplication({ sync })

      fireEvent.click(screen.getByTestId('app-reset-btn'))
      fireEvent.click(screen.getByTestId('app-reset-confirm'))

      await waitFor(() => {
        expect(mockAppConfigReload).toHaveBeenCalledOnce()
      })
      expect(sync.resetAfterAppSettings).toHaveBeenCalledOnce()
    })

    it('reads nothing again when the reset of application settings throws', async () => {
      mockResetLocalTargets.mockRejectedValueOnce(new Error('ipc'))
      const sync = makeSyncMock()
      renderAndSwitchToApplication({ sync })

      fireEvent.click(screen.getByTestId('app-reset-btn'))
      fireEvent.click(screen.getByTestId('app-reset-confirm'))

      await waitFor(() => {
        expect(screen.getByTestId('app-settings-reset-error')).toHaveTextContent('statusBar.sync.error')
      })
      expect(mockAppConfigReload).not.toHaveBeenCalled()
      expect(sync.resetAfterAppSettings).not.toHaveBeenCalled()
    })
  })

  describe('sync tree', () => {
    it('renders sync branch in sidebar', () => {
      render(<DataModal {...makeProps()} />)
      expect(screen.getByTestId('nav-sync')).toBeInTheDocument()
    })

    it('puts Trash last under Sync and lists it only when opened', async () => {
      const listTrash = vi.fn().mockResolvedValue({ success: true, files: [] })
      render(<DataModal {...makeProps({ sync: makeSyncMock({ listTrash }) })} />)
      fireEvent.click(screen.getByTestId('nav-sync'))

      const leaves = screen.getAllByTestId(/^nav-sync-(cloud-data|trash)$/)
      expect(leaves.map((leaf) => leaf.dataset.testid)).toEqual(['nav-sync-cloud-data', 'nav-sync-trash'])
      expect(listTrash).not.toHaveBeenCalled()

      fireEvent.click(screen.getByTestId('nav-sync-trash'))

      await waitFor(() => expect(screen.getByTestId('trash-empty')).toBeInTheDocument())
      expect(listTrash).toHaveBeenCalledTimes(1)
      expect(screen.getByTestId('data-nav-breadcrumb')).toHaveTextContent('dataModal.sync›dataModal.trash')
    })
  })

  describe('Sync > Typing', () => {
    const syncOn = () => makeProps({ sync: makeSyncMock({ authStatus: { authenticated: true }, hasPassword: true }) })

    it('lists the keyboards only another device typed on as soon as the modal opens', async () => {
      mockTypingAnalyticsListKeyboards.mockResolvedValue([{ uid: 'kb-local', productName: 'Local KB', vendorId: 1, productId: 2 }])
      mockSyncScanRemote.mockResolvedValue(fullScanResult({
        keyboards: ['kb-named', 'kb-unnamed'],
        typingKeyboards: ['kb-named', 'kb-unnamed'],
        keyboardNames: { 'kb-named': 'Named KB' },
      }))
      render(<DataModal {...syncOn()} />)
      fireEvent.click(screen.getByTestId('nav-sync'))
      fireEvent.click(await screen.findByTestId('nav-sync-typing'))

      expect(screen.getByTestId('nav-sync-typing-kb-named')).toHaveTextContent('Named KB')
      expect(screen.getByTestId('nav-sync-typing-kb-unnamed')).toHaveTextContent('kb-unnamed')
      expect(screen.getByTestId('nav-sync-typing-kb-local')).toHaveTextContent('Local KB')
    })

    it('hides the branch when neither this machine nor another device has typing', async () => {
      render(<DataModal {...syncOn()} />)
      fireEvent.click(screen.getByTestId('nav-sync'))
      await screen.findByTestId('nav-sync-empty')

      expect(screen.queryByTestId('nav-sync-typing')).not.toBeInTheDocument()
    })
  })

  describe('Sync > Cloud Data (B: global remote reset targets)', () => {
    // CloudDataContent reuses useDataNavTree's own raw scan (fix: scan
    // reuse) instead of running a private scanRemote() — so populating
    // it here means driving `window.vialAPI.syncScanRemote` (what
    // useDataNavTree's handleSyncScan calls) with sync "enabled"
    // (authenticated + a password set), the same gate the nav tree's
    // own auto-scan effect checks.
    const SYNC_ENABLED_SYNC_MOCK_OVERRIDES = { authStatus: { authenticated: true }, hasPassword: true }

    async function renderAndSwitchToCloudData(overrides?: Partial<Parameters<typeof DataModal>[0]>) {
      const result = render(<DataModal {...makeProps({
        sync: makeSyncMock(SYNC_ENABLED_SYNC_MOCK_OVERRIDES),
        ...overrides,
      })} />)
      fireEvent.click(screen.getByTestId('nav-sync'))
      // The Cloud Data leaf renders unconditionally, even mid-scan (N5) —
      // this just waits for the Sync branch's own auto-scan to settle so
      // CloudDataContent's `scanResult` prop (reused from the same scan,
      // not a private one) is populated before switching to it.
      await waitFor(() => expect(screen.getByTestId('nav-sync-cloud-data')).toBeInTheDocument())
      fireEvent.click(screen.getByTestId('nav-sync-cloud-data'))
      return result
    }

    it('always shows the Cloud Data leaf under Sync', () => {
      render(<DataModal {...makeProps()} />)
      fireEvent.click(screen.getByTestId('nav-sync'))
      expect(screen.getByTestId('nav-sync-cloud-data')).toBeInTheDocument()
    })

    it('shows an empty state when nothing exists on the remote', async () => {
      mockSyncScanRemote.mockResolvedValue(fullScanResult())
      await renderAndSwitchToCloudData()

      await waitFor(() => expect(screen.getByTestId('cloud-data-empty')).toBeInTheDocument())
    })

    it('shows only the targets present on the remote, driven by scanRemoteData', async () => {
      mockSyncScanRemote.mockResolvedValue(fullScanResult({ themePacks: ['theme-a'] }))
      await renderAndSwitchToCloudData()

      await waitFor(() => expect(screen.getByTestId('cloud-data-row-themePacks')).toBeInTheDocument())
      expect(screen.queryByTestId('cloud-data-row-favorites')).not.toBeInTheDocument()
      expect(screen.queryByTestId('cloud-data-row-keyLabels')).not.toBeInTheDocument()
    })

    it('requires a two-step confirm before calling resetSyncTargets', async () => {
      mockSyncScanRemote.mockResolvedValue(fullScanResult({ themePacks: ['theme-a'] }))
      const resetSyncTargets = vi.fn().mockResolvedValue({ success: true })
      await renderAndSwitchToCloudData({ sync: makeSyncMock({ ...SYNC_ENABLED_SYNC_MOCK_OVERRIDES, resetSyncTargets }) })

      await waitFor(() => expect(screen.getByTestId('cloud-data-reset-themePacks')).toBeInTheDocument())
      fireEvent.click(screen.getByTestId('cloud-data-reset-themePacks'))
      expect(resetSyncTargets).not.toHaveBeenCalled()
      expect(screen.getByTestId('cloud-data-confirm-themePacks')).toBeInTheDocument()

      await act(async () => {
        fireEvent.click(screen.getByTestId('cloud-data-confirm-themePacks'))
      })
      expect(resetSyncTargets).toHaveBeenCalledWith({ keyboards: false, favorites: false, themePacks: true })
    })

    it('cancel returns to the un-confirmed reset button without calling resetSyncTargets', async () => {
      mockSyncScanRemote.mockResolvedValue(fullScanResult({ themePacks: ['theme-a'] }))
      const resetSyncTargets = vi.fn().mockResolvedValue({ success: true })
      await renderAndSwitchToCloudData({ sync: makeSyncMock({ ...SYNC_ENABLED_SYNC_MOCK_OVERRIDES, resetSyncTargets }) })

      await waitFor(() => expect(screen.getByTestId('cloud-data-reset-themePacks')).toBeInTheDocument())
      fireEvent.click(screen.getByTestId('cloud-data-reset-themePacks'))
      fireEvent.click(screen.getByTestId('cloud-data-cancel-themePacks'))

      expect(resetSyncTargets).not.toHaveBeenCalled()
      expect(screen.getByTestId('cloud-data-reset-themePacks')).toBeInTheDocument()
    })

    // C2: the index file can outlive every pack id it once listed (all
    // tombstoned and GC'd) — hasI18nData/hasThemesData cover that dead
    // zone so the row still shows up with an empty id array.
    it('shows the i18nPacks/themePacks row from hasI18nData/hasThemesData alone (index survives with zero pack ids)', async () => {
      mockSyncScanRemote.mockResolvedValue(fullScanResult({ hasI18nData: true, hasThemesData: true }))
      await renderAndSwitchToCloudData()

      await waitFor(() => expect(screen.getByTestId('cloud-data-row-i18nPacks')).toBeInTheDocument())
      expect(screen.getByTestId('cloud-data-row-themePacks')).toBeInTheDocument()
    })

    it('does not show the i18nPacks/themePacks row when both the index and every pack id are absent', async () => {
      mockSyncScanRemote.mockResolvedValue(fullScanResult())
      await renderAndSwitchToCloudData()

      await waitFor(() => expect(screen.getByTestId('cloud-data-empty')).toBeInTheDocument())
      expect(screen.queryByTestId('cloud-data-row-i18nPacks')).not.toBeInTheDocument()
      expect(screen.queryByTestId('cloud-data-row-themePacks')).not.toBeInTheDocument()
    })
  })

  describe('Sync > Cloud Data — Undecryptable Files (M5, Option A)', () => {
    const SYNC_ENABLED_SYNC_MOCK_OVERRIDES = { authStatus: { authenticated: true }, hasPassword: true }
    const UNDECRYPTABLE_FILE = { fileId: 'file-1', fileName: 'keyboards_abc_settings.enc', syncUnit: 'keyboards/abc/settings' }

    async function renderAndSwitchToCloudData(overrides?: Partial<Parameters<typeof DataModal>[0]>) {
      const result = render(<DataModal {...makeProps({
        sync: makeSyncMock(SYNC_ENABLED_SYNC_MOCK_OVERRIDES),
        ...overrides,
      })} />)
      fireEvent.click(screen.getByTestId('nav-sync'))
      await waitFor(() => expect(screen.getByTestId('nav-sync-cloud-data')).toBeInTheDocument())
      fireEvent.click(screen.getByTestId('nav-sync-cloud-data'))
      return result
    }

    it('lists undecryptable files with a count and per-file delete row', async () => {
      mockSyncScanRemote.mockResolvedValue(fullScanResult({ undecryptable: [UNDECRYPTABLE_FILE] }))
      await renderAndSwitchToCloudData()

      await waitFor(() => expect(screen.getByTestId('cloud-data-undecryptable-count')).toBeInTheDocument())
      expect(screen.getByTestId(`undecryptable-file-${UNDECRYPTABLE_FILE.fileId}`)).toBeInTheDocument()
      expect(screen.getByTestId(`undecryptable-delete-${UNDECRYPTABLE_FILE.fileId}`)).toBeInTheDocument()
    })

    it('requires a two-step confirm before calling deleteFiles, then rescans', async () => {
      mockSyncScanRemote.mockResolvedValue(fullScanResult({ undecryptable: [UNDECRYPTABLE_FILE] }))
      const deleteFiles = vi.fn().mockResolvedValue({ success: true })
      await renderAndSwitchToCloudData({ sync: makeSyncMock({ ...SYNC_ENABLED_SYNC_MOCK_OVERRIDES, deleteFiles }) })

      await waitFor(() => expect(screen.getByTestId(`undecryptable-delete-${UNDECRYPTABLE_FILE.fileId}`)).toBeInTheDocument())
      fireEvent.click(screen.getByTestId(`undecryptable-delete-${UNDECRYPTABLE_FILE.fileId}`))
      expect(deleteFiles).not.toHaveBeenCalled()
      expect(screen.getByTestId(`undecryptable-delete-confirm-${UNDECRYPTABLE_FILE.fileId}`)).toBeInTheDocument()

      mockSyncScanRemote.mockResolvedValue(fullScanResult())
      await act(async () => {
        fireEvent.click(screen.getByTestId(`undecryptable-delete-confirm-${UNDECRYPTABLE_FILE.fileId}`))
      })
      expect(deleteFiles).toHaveBeenCalledWith([UNDECRYPTABLE_FILE.fileId])
      await waitFor(() => expect(screen.getByTestId('cloud-data-empty')).toBeInTheDocument())
    })

    it('cancel returns to the un-confirmed delete button without calling deleteFiles', async () => {
      mockSyncScanRemote.mockResolvedValue(fullScanResult({ undecryptable: [UNDECRYPTABLE_FILE] }))
      const deleteFiles = vi.fn().mockResolvedValue({ success: true })
      await renderAndSwitchToCloudData({ sync: makeSyncMock({ ...SYNC_ENABLED_SYNC_MOCK_OVERRIDES, deleteFiles }) })

      await waitFor(() => expect(screen.getByTestId(`undecryptable-delete-${UNDECRYPTABLE_FILE.fileId}`)).toBeInTheDocument())
      fireEvent.click(screen.getByTestId(`undecryptable-delete-${UNDECRYPTABLE_FILE.fileId}`))
      fireEvent.click(screen.getByTestId(`undecryptable-delete-cancel-${UNDECRYPTABLE_FILE.fileId}`))

      expect(deleteFiles).not.toHaveBeenCalled()
      expect(screen.getByTestId(`undecryptable-delete-${UNDECRYPTABLE_FILE.fileId}`)).toBeInTheDocument()
    })
  })
})
