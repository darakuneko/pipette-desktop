// SPDX-License-Identifier: GPL-2.0-or-later
// Type definition for the vialAPI the Tauri shim installs on window
// (src/tauri-shim/install.ts)

import type {
  DeviceInfo,
  KeyboardDefinition,
  KeyboardId,
  ProbeResult,
  TapDanceEntry,
  ComboEntry,
  KeyOverrideEntry,
  AltRepeatKeyEntry,
  DynamicEntryCounts,
  UnlockStatus,
} from './protocol'
import type { SnapshotMeta, SnapshotUpdateOptions } from './snapshot-store'
import type { AnalyzeFilterSnapshotMeta } from './analyze-filter-store'
import type { RunKeystrokeLog, RunLogMeta } from './typing-run-log'
import type { FavoriteType, SavedFavoriteMeta, FavoriteImportResult } from './favorite-store'
import type { KeyLabelMeta, KeyLabelRecord, KeyLabelStoreResult, KeyLabelImportBatchResult } from './key-label-store'
import type { TypingTestTextMeta, TypingTestTextRecord, TypingTestTextStoreResult } from './typing-test-text-store'
import type { HubKeyLabelItem, HubKeyLabelListResponse, HubKeyLabelListParams, HubKeyLabelTimestampsResponse } from './hub-key-label'
import type {
  I18nPackMeta,
  I18nPackRecord,
  I18nPackStoreResult,
  I18nPackImportDialogResult,
  I18nPackImportApplyOptions,
} from './i18n-store'
import type {
  ThemePackMeta,
  ThemePackRecord,
  ThemePackStoreResult,
  ThemePackImportDialogResult,
  ThemePackImportApplyOptions,
} from './theme-store'
import type { AppConfig } from './app-config'
import type { DeviceScope } from './analyze-filters'
import type { SyncAuthStatus, SyncProgress, PasswordStrength, SyncResetTargets, LocalResetTargets, UndecryptableFile, SyncScope, SyncDataScanResult, StoredKeyboardInfo, SyncOperationResult, ImportLocalDataResult, PasswordChangeStatus, PasswordChangeDeleteResult, PasswordChangeLockStatus, SyncFormatStatus, SyncTrashListResult, SyncTrashDeleteResult, StoredPasswordStatus } from './sync'
import type { PipetteSettings, PipetteSettingsPatch, PooledTypingTestResult } from './pipette-settings'
import type {
  TypingActivityCell,
  TypingAnalyticsDeviceInfoBundle,
  TypingAnalyticsEvent,
  TypingDailySummary,
  TypingHeatmapByCell,
  TypingIntervalDailySummary,
  TypingKeyboardSummary,
  TypingKeymapSnapshot,
  TypingKeymapSnapshotSummary,
  TypingLayerUsageRow,
  TypingMatrixCellRow,
  TypingMatrixCellDailyRow,
  TypingMinuteStatsRow,
  TypingRolloverMinuteRow,
  TypingDurationCell,
  TypingSessionRow,
  TypingBksMinuteRow,
  TypingAnalyticsImportResult,
  PeakRecords,
  TypingBigramAggregateOptions,
  TypingBigramAggregateResult,
  TypingBigramAggregateView,
  LayoutComparisonOptions,
  LayoutComparisonResult,
} from './typing-analytics'
import type { LanguageListEntry } from './language-store'
import type { AozoraImportResult } from './aozora-import'
import type { HubUploadPostParams, HubUpdatePostParams, HubPatchPostParams, HubUploadResult, HubDeleteResult, HubFetchMyPostsResult, HubFetchMyKeyboardPostsResult, HubFetchMyPostsParams, HubUserResult, HubUploadFavoritePostParams, HubUpdateFavoritePostParams, HubUploadAnalyticsPostParams, HubUpdateAnalyticsPostParams, HubPreviewAnalyticsPostParams, HubAnalyticsPreview, HubUploadI18nPostParams, HubUpdateI18nPostParams, HubI18nListParams, HubI18nListResponse, HubI18nExportV1, HubI18nPackTimestampsResponse, HubUploadThemePostParams, HubUpdateThemePostParams, HubThemeListParams, HubThemeListResponse, HubThemePackBody, HubThemePackTimestampsResponse, HubPrivateUploadResult, HubPrivateKind, HubPrivateUploadPostParams, HubPrivateUploadFavoritePostParams, HubPrivateUploadAnalyticsPostParams } from './hub'
import type { HubPrivateLink } from './hub-private'
import type { NotificationFetchResult } from './notification'
import type { McpBackupResult, McpInstallResult, McpRequest, McpResponse, McpStatus } from './mcp'
import type { UpdateCheckResult, UpdateFailure, UpdateInstallResult, UpdateProgress } from './update'

export interface VialAPI {
  // Device Management
  listDevices(): Promise<DeviceInfo[]>
  openDevice(vendorId: number, productId: number, serialNumber?: string, path?: string): Promise<boolean>
  closeDevice(): Promise<void>
  isDeviceOpen(): Promise<boolean>
  probeDevice(vendorId: number, productId: number, serialNumber?: string, path?: string): Promise<ProbeResult>

  // VIA Protocol
  getProtocolVersion(): Promise<number>
  getLayerCount(): Promise<number>
  getKeymapBuffer(offset: number, size: number): Promise<number[]>
  setKeycode(layer: number, row: number, col: number, keycode: number): Promise<void>
  getLayoutOptions(): Promise<number>
  setLayoutOptions(options: number): Promise<void>

  // Vial Protocol
  getKeyboardId(): Promise<KeyboardId>
  getDefinitionSize(): Promise<number>
  getDefinitionRaw(size: number): Promise<number[]>
  getDefinition(): Promise<KeyboardDefinition | null>
  getEncoder(layer: number, index: number): Promise<[number, number]>
  setEncoder(
    layer: number,
    index: number,
    direction: number,
    keycode: number,
  ): Promise<void>

  // Macro
  getMacroCount(): Promise<number>
  getMacroBufferSize(): Promise<number>
  getMacroBuffer(totalSize: number): Promise<number[]>
  setMacroBuffer(data: number[]): Promise<void>

  // Lighting
  getLightingValue(id: number): Promise<number[]>
  setLightingValue(id: number, ...args: number[]): Promise<void>
  saveLighting(): Promise<void>

  // VialRGB
  getVialRGBInfo(): Promise<{ version: number; maxBrightness: number }>
  getVialRGBMode(): Promise<{ mode: number; speed: number; hue: number; sat: number; val: number }>
  getVialRGBSupported(): Promise<number[]>
  setVialRGBMode(mode: number, speed: number, hue: number, sat: number, val: number): Promise<void>

  // Lock/Unlock
  getUnlockStatus(): Promise<UnlockStatus>
  unlockStart(): Promise<void>
  unlockPoll(): Promise<number[]>
  lock(): Promise<void>

  // Dynamic Entries
  getDynamicEntryCount(): Promise<DynamicEntryCounts>
  getTapDance(index: number): Promise<TapDanceEntry>
  setTapDance(index: number, entry: TapDanceEntry): Promise<void>
  getCombo(index: number): Promise<ComboEntry>
  setCombo(index: number, entry: ComboEntry): Promise<void>
  getKeyOverride(index: number): Promise<KeyOverrideEntry>
  setKeyOverride(index: number, entry: KeyOverrideEntry): Promise<void>
  getAltRepeatKey(index: number): Promise<AltRepeatKeyEntry>
  setAltRepeatKey(index: number, entry: AltRepeatKeyEntry): Promise<void>

  // QMK Settings
  qmkSettingsQuery(startId: number): Promise<number[]>
  qmkSettingsGet(qsid: number): Promise<number[]>
  qmkSettingsSet(qsid: number, data: number[]): Promise<void>
  qmkSettingsReset(): Promise<void>

  // Matrix Tester
  getMatrixState(): Promise<number[]>

  // File I/O (IPC to main for native file dialogs)
  saveLayout(json: string, deviceName?: string): Promise<{ success: boolean; filePath?: string; error?: string }>
  loadLayout(title?: string, extensions?: string[]): Promise<{ success: boolean; data?: string; filePath?: string; error?: string }>
  exportKeymapC(content: string, deviceName?: string): Promise<{ success: boolean; filePath?: string; error?: string }>
  exportPdf(base64Data: string, deviceName?: string): Promise<{ success: boolean; filePath?: string; error?: string }>
  exportCsv(content: string, defaultName?: string): Promise<{ success: boolean; filePath?: string; error?: string }>
  exportCsvBundle(
    files: ReadonlyArray<{ name: string; content: string }>,
  ): Promise<{ success: boolean; dirPath?: string; files?: string[]; error?: string }>
  exportJson(content: string, defaultName?: string): Promise<{ success: boolean; filePath?: string; error?: string }>
  sideloadJson(title?: string): Promise<{ success: boolean; data?: unknown; error?: string }>

  // Snapshot Store (internal save/load)
  snapshotStoreList(uid: string): Promise<{ success: boolean; entries?: SnapshotMeta[]; error?: string }>
  snapshotStoreSave(uid: string, json: string, deviceName: string, label: string, vilVersion?: number): Promise<{ success: boolean; entry?: SnapshotMeta; error?: string }>
  snapshotStoreReplace(uid: string, entryId: string, json: string, deviceName: string, label: string, vilVersion?: number, hubPostId?: string): Promise<{ success: boolean; entry?: SnapshotMeta; error?: string }>
  snapshotStoreLoad(uid: string, entryId: string): Promise<{ success: boolean; data?: string; error?: string }>
  snapshotStoreUpdate(uid: string, entryId: string, json: string, vilVersion?: number, options?: SnapshotUpdateOptions): Promise<{ success: boolean; error?: string }>
  snapshotStoreRename(uid: string, entryId: string, newLabel: string): Promise<{ success: boolean; error?: string }>
  snapshotStoreDelete(uid: string, entryId: string): Promise<{ success: boolean; error?: string }>

  // Analyze Filter Store (per-keyboard search-condition snapshots)
  analyzeFilterStoreList(uid: string): Promise<{ success: boolean; entries?: AnalyzeFilterSnapshotMeta[]; error?: string }>
  analyzeFilterStoreSave(uid: string, json: string, label: string, summary?: string): Promise<{ success: boolean; entry?: AnalyzeFilterSnapshotMeta; error?: string }>
  analyzeFilterStoreReplace(uid: string, entryId: string, json: string, label: string, summary?: string): Promise<{ success: boolean; entry?: AnalyzeFilterSnapshotMeta; error?: string }>
  analyzeFilterStoreLoad(uid: string, entryId: string): Promise<{ success: boolean; data?: string; error?: string }>
  analyzeFilterStoreUpdate(uid: string, entryId: string, json: string): Promise<{ success: boolean; error?: string }>
  analyzeFilterStoreRename(uid: string, entryId: string, newLabel: string): Promise<{ success: boolean; error?: string }>
  analyzeFilterStoreDelete(uid: string, entryId: string): Promise<{ success: boolean; error?: string }>

  // --- Typing Run Log Store (per-run raw keystroke log) ---
  typingRunLogSave(uid: string, log: RunKeystrokeLog): Promise<{ success: boolean; entry?: RunLogMeta; error?: string }>
  typingRunLogList(uid: string): Promise<{ success: boolean; entries?: RunLogMeta[]; error?: string }>
  typingRunLogGet(uid: string, runId: string): Promise<{ success: boolean; data?: RunKeystrokeLog; error?: string }>

  // Favorite Store (internal save/load)
  favoriteStoreList(type: string): Promise<{ success: boolean; entries?: SavedFavoriteMeta[]; error?: string }>
  favoriteStoreSave(type: string, json: string, label: string): Promise<{ success: boolean; entry?: SavedFavoriteMeta; error?: string }>
  favoriteStoreLoad(type: string, entryId: string): Promise<{ success: boolean; data?: string; error?: string }>
  favoriteStoreRename(type: string, entryId: string, newLabel: string): Promise<{ success: boolean; error?: string }>
  favoriteStoreDelete(type: string, entryId: string): Promise<{ success: boolean; error?: string }>
  favoriteStoreExport(scope: string, vialProtocol: number, entryId?: string): Promise<{ success: boolean; error?: string }>
  favoriteStoreExportCurrent(scope: string, vialProtocol: number, data: string): Promise<{ success: boolean; error?: string }>
  favoriteStoreImport(): Promise<FavoriteImportResult>
  favoriteStoreImportToCurrent(scope: string): Promise<{ success: boolean; data?: unknown; error?: string }>

  // Key Label Store (local)
  keyLabelStoreList(): Promise<KeyLabelStoreResult<KeyLabelMeta[]>>
  keyLabelStoreListAll(): Promise<KeyLabelStoreResult<KeyLabelMeta[]>>
  keyLabelStoreGet(id: string): Promise<KeyLabelStoreResult<KeyLabelRecord>>
  keyLabelStoreRename(id: string, newName: string): Promise<KeyLabelStoreResult<KeyLabelMeta>>
  keyLabelStoreDelete(id: string): Promise<KeyLabelStoreResult<void>>
  keyLabelStoreImport(): Promise<KeyLabelStoreResult<KeyLabelImportBatchResult>>
  keyLabelStoreExport(id: string): Promise<KeyLabelStoreResult<{ filePath: string }>>
  keyLabelStoreReorder(orderedIds: string[]): Promise<KeyLabelStoreResult<void>>
  keyLabelStoreSetHubPostId(id: string, hubPostId: string | null): Promise<KeyLabelStoreResult<KeyLabelMeta>>
  keyLabelStoreHasName(name: string, excludeId?: string): Promise<KeyLabelStoreResult<boolean>>

  // Typing Test Text Store
  typingTestTextStoreList(): Promise<TypingTestTextStoreResult<TypingTestTextMeta[]>>
  typingTestTextStoreGet(id: string): Promise<TypingTestTextStoreResult<TypingTestTextRecord>>
  typingTestTextStoreRename(id: string, newName: string): Promise<TypingTestTextStoreResult<TypingTestTextMeta>>
  typingTestTextStoreDelete(id: string): Promise<TypingTestTextStoreResult<void>>
  typingTestTextStoreImport(): Promise<TypingTestTextStoreResult<TypingTestTextMeta>>
  typingTestTextStoreImportConfirm(): Promise<TypingTestTextStoreResult<TypingTestTextMeta>>
  /** Saves `text` as a new text named `name`, with a file import's limits. */
  typingTestTextStoreSave(name: string, text: string): Promise<TypingTestTextStoreResult<TypingTestTextMeta>>

  // Key Label Hub
  keyLabelHubList(params?: HubKeyLabelListParams): Promise<KeyLabelStoreResult<HubKeyLabelListResponse>>
  keyLabelHubDetail(hubPostId: string): Promise<KeyLabelStoreResult<HubKeyLabelItem>>
  keyLabelHubDownload(hubPostId: string): Promise<KeyLabelStoreResult<KeyLabelMeta>>
  keyLabelHubUpload(localId: string): Promise<KeyLabelStoreResult<KeyLabelMeta>>
  keyLabelHubUpdate(localId: string): Promise<KeyLabelStoreResult<KeyLabelMeta>>
  keyLabelHubSync(localId: string): Promise<KeyLabelStoreResult<KeyLabelMeta>>
  keyLabelHubTimestamps(ids: string[]): Promise<KeyLabelStoreResult<HubKeyLabelTimestampsResponse>>
  keyLabelHubDelete(localId: string): Promise<KeyLabelStoreResult<void>>

  // Pipette Settings Store
  pipetteSettingsGet(uid: string): Promise<PipetteSettings | null>
  /** Field-level merge persist: only the defined keys of `partial` are
   * written, so concurrent writers never clobber each other's fields. */
  pipetteSettingsPatch(uid: string, partial: PipetteSettingsPatch): Promise<{ success: boolean; error?: string }>
  /** Creates the keyboard's local sync directory without writing a settings file. */
  pipetteSettingsEnsureDir(uid: string): Promise<{ success: boolean; error?: string }>
  /** Every locally-stored keyboard's saved typing-test results, pooled flat
   * (each tagged with its keyboard name) for the keyboard-agnostic
   * Measurement-row comparison baseline. */
  pipetteSettingsListAllTypingResults(): Promise<PooledTypingTestResult[]>

  // Typing Analytics
  typingAnalyticsEvent(event: TypingAnalyticsEvent): Promise<void>
  typingAnalyticsFlush(uid: string): Promise<void>
  typingAnalyticsListAppsForRange(
    uid: string,
    sinceMs: number,
    untilMs: number,
    scope: unknown,
  ): Promise<{ name: string; keystrokes: number; activeMs: number }[]>
  typingAnalyticsListTypingTestsForRange(
    uid: string,
    sinceMs: number,
    untilMs: number,
    scope: unknown,
  ): Promise<{ name: string; keystrokes: number; activeMs: number }[]>
  /** Distinct run ids in range, narrowed to the selected material(s). The
   * analytics DB is the source of truth for which runs exist; labels are
   * resolved separately from typingTestResults. `firstMs` is the run's
   * start minute, for labeling runs with no saved result. */
  typingAnalyticsListTypingTestRunsForRange(
    uid: string,
    sinceMs: number,
    untilMs: number,
    scope: unknown,
    typingTestScopes: string[],
  ): Promise<{ runId: string; keystrokes: number; firstMs: number }[]>
  typingAnalyticsGetAppUsageForRange(
    uid: string,
    sinceMs: number,
    untilMs: number,
    scope: unknown,
  ): Promise<{ name: string; keystrokes: number; activeMs: number }[]>
  typingAnalyticsGetWpmByAppForRange(
    uid: string,
    sinceMs: number,
    untilMs: number,
    scope: unknown,
  ): Promise<{ name: string; keystrokes: number; activeMs: number }[]>
  typingAnalyticsListKeyboards(): Promise<TypingKeyboardSummary[]>
  typingAnalyticsListItems(uid: string, appScopes?: string[], typingTestScopes?: string[], runIdScopes?: string[]): Promise<TypingDailySummary[]>
  typingAnalyticsDeleteItems(uid: string, dates: string[]): Promise<{ success: boolean; error?: string }>
  typingAnalyticsDeleteAll(uid: string): Promise<{ success: boolean; error?: string }>
  typingAnalyticsGetMatrixHeatmap(uid: string, layer: number, sinceMs: number): Promise<TypingHeatmapByCell>
  typingAnalyticsListItemsLocal(uid: string, appScopes?: string[], typingTestScopes?: string[], runIdScopes?: string[]): Promise<TypingDailySummary[]>
  typingAnalyticsListDeviceInfos(uid: string): Promise<TypingAnalyticsDeviceInfoBundle | null>
  typingAnalyticsListItemsForHash(uid: string, machineHash: string, appScopes?: string[], typingTestScopes?: string[], runIdScopes?: string[]): Promise<TypingDailySummary[]>
  typingAnalyticsListIntervalItems(uid: string): Promise<TypingIntervalDailySummary[]>
  typingAnalyticsListIntervalItemsLocal(uid: string): Promise<TypingIntervalDailySummary[]>
  typingAnalyticsListIntervalItemsForHash(uid: string, machineHash: string): Promise<TypingIntervalDailySummary[]>
  typingAnalyticsListActivityGrid(uid: string, sinceMs: number, untilMs: number, appScopes?: string[], typingTestScopes?: string[], runIdScopes?: string[]): Promise<TypingActivityCell[]>
  typingAnalyticsListActivityGridLocal(uid: string, sinceMs: number, untilMs: number, appScopes?: string[], typingTestScopes?: string[], runIdScopes?: string[]): Promise<TypingActivityCell[]>
  typingAnalyticsListActivityGridForHash(uid: string, machineHash: string, sinceMs: number, untilMs: number, appScopes?: string[], typingTestScopes?: string[], runIdScopes?: string[]): Promise<TypingActivityCell[]>
  typingAnalyticsListLayerUsage(uid: string, sinceMs: number, untilMs: number, appScopes?: string[], typingTestScopes?: string[], runIdScopes?: string[]): Promise<TypingLayerUsageRow[]>
  typingAnalyticsListLayerUsageLocal(uid: string, sinceMs: number, untilMs: number, appScopes?: string[], typingTestScopes?: string[], runIdScopes?: string[]): Promise<TypingLayerUsageRow[]>
  typingAnalyticsListLayerUsageForHash(uid: string, machineHash: string, sinceMs: number, untilMs: number, appScopes?: string[], typingTestScopes?: string[], runIdScopes?: string[]): Promise<TypingLayerUsageRow[]>
  typingAnalyticsListMatrixCells(uid: string, sinceMs: number, untilMs: number, appScopes?: string[], typingTestScopes?: string[], runIdScopes?: string[]): Promise<TypingMatrixCellRow[]>
  typingAnalyticsListMatrixCellsLocal(uid: string, sinceMs: number, untilMs: number, appScopes?: string[], typingTestScopes?: string[], runIdScopes?: string[]): Promise<TypingMatrixCellRow[]>
  typingAnalyticsListMatrixCellsForHash(uid: string, machineHash: string, sinceMs: number, untilMs: number, appScopes?: string[], typingTestScopes?: string[], runIdScopes?: string[]): Promise<TypingMatrixCellRow[]>
  typingAnalyticsListMatrixCellsByDay(uid: string, sinceMs: number, untilMs: number, appScopes?: string[], typingTestScopes?: string[], runIdScopes?: string[]): Promise<TypingMatrixCellDailyRow[]>
  typingAnalyticsListMatrixCellsByDayLocal(uid: string, sinceMs: number, untilMs: number, appScopes?: string[], typingTestScopes?: string[], runIdScopes?: string[]): Promise<TypingMatrixCellDailyRow[]>
  typingAnalyticsListMatrixCellsByDayForHash(uid: string, machineHash: string, sinceMs: number, untilMs: number, appScopes?: string[], typingTestScopes?: string[], runIdScopes?: string[]): Promise<TypingMatrixCellDailyRow[]>
  typingAnalyticsListMinuteStats(uid: string, sinceMs: number, untilMs: number, appScopes?: string[], typingTestScopes?: string[], runIdScopes?: string[]): Promise<TypingMinuteStatsRow[]>
  typingAnalyticsListMinuteStatsLocal(uid: string, sinceMs: number, untilMs: number, appScopes?: string[], typingTestScopes?: string[], runIdScopes?: string[]): Promise<TypingMinuteStatsRow[]>
  typingAnalyticsListMinuteStatsForHash(uid: string, machineHash: string, sinceMs: number, untilMs: number, appScopes?: string[], typingTestScopes?: string[], runIdScopes?: string[]): Promise<TypingMinuteStatsRow[]>
  typingAnalyticsListSessions(uid: string, sinceMs: number, untilMs: number): Promise<TypingSessionRow[]>
  typingAnalyticsListSessionsLocal(uid: string, sinceMs: number, untilMs: number): Promise<TypingSessionRow[]>
  typingAnalyticsListSessionsForHash(uid: string, machineHash: string, sinceMs: number, untilMs: number): Promise<TypingSessionRow[]>
  typingAnalyticsListBksMinute(uid: string, sinceMs: number, untilMs: number, appScopes?: string[], typingTestScopes?: string[], runIdScopes?: string[]): Promise<TypingBksMinuteRow[]>
  typingAnalyticsListBksMinuteLocal(uid: string, sinceMs: number, untilMs: number, appScopes?: string[], typingTestScopes?: string[], runIdScopes?: string[]): Promise<TypingBksMinuteRow[]>
  typingAnalyticsListBksMinuteForHash(uid: string, machineHash: string, sinceMs: number, untilMs: number, appScopes?: string[], typingTestScopes?: string[], runIdScopes?: string[]): Promise<TypingBksMinuteRow[]>
  typingAnalyticsGetPeakRecords(uid: string, sinceMs: number, untilMs: number, appScopes?: string[], typingTestScopes?: string[], runIdScopes?: string[]): Promise<PeakRecords>
  typingAnalyticsGetPeakRecordsLocal(uid: string, sinceMs: number, untilMs: number, appScopes?: string[], typingTestScopes?: string[], runIdScopes?: string[]): Promise<PeakRecords>
  typingAnalyticsGetPeakRecordsForHash(uid: string, machineHash: string, sinceMs: number, untilMs: number, appScopes?: string[], typingTestScopes?: string[], runIdScopes?: string[]): Promise<PeakRecords>
  typingAnalyticsSaveKeymapSnapshot(partial: Omit<TypingKeymapSnapshot, 'machineHash'>): Promise<{ saved: boolean; savedAt: number | null }>
  typingAnalyticsGetKeymapSnapshotForRange(uid: string, fromMs: number, toMs: number): Promise<TypingKeymapSnapshot | null>
  typingAnalyticsListKeymapSnapshots(uid: string): Promise<TypingKeymapSnapshotSummary[]>
  typingAnalyticsGetMatrixHeatmapForRange(uid: string, layer: number, sinceMs: number, untilMs: number, scope: DeviceScope, appScopes?: string[], typingTestScopes?: string[], runIdScopes?: string[]): Promise<TypingHeatmapByCell>
  typingAnalyticsGetBigramAggregateForRange(uid: string, sinceMs: number, untilMs: number, view: TypingBigramAggregateView, scope: DeviceScope, options?: TypingBigramAggregateOptions, appScopes?: string[], typingTestScopes?: string[], runIdScopes?: string[]): Promise<TypingBigramAggregateResult>
  typingAnalyticsListRolloverMinutes(uid: string, scope: DeviceScope, sinceMs: number, untilMs: number, appScopes?: string[], typingTestScopes?: string[], runIdScopes?: string[]): Promise<TypingRolloverMinuteRow[]>
  typingAnalyticsListDurationCells(uid: string, scope: DeviceScope, sinceMs: number, untilMs: number, appScopes?: string[], typingTestScopes?: string[], runIdScopes?: string[]): Promise<TypingDurationCell[]>
  typingAnalyticsGetLayoutComparisonForRange(uid: string, sinceMs: number, untilMs: number, scope: DeviceScope, options: LayoutComparisonOptions, appScopes?: string[], typingTestScopes?: string[], runIdScopes?: string[]): Promise<LayoutComparisonResult | null>
  typingAnalyticsListLocalDeviceDays(uid: string, machineHash: string): Promise<string[]>
  typingAnalyticsListRemoteCloudHashes(uid: string): Promise<string[]>
  typingAnalyticsListRemoteCloudDays(uid: string, machineHash: string): Promise<string[]>
  typingAnalyticsFetchRemoteDay(uid: string, machineHash: string, utcDay: string): Promise<boolean>
  /** Deletes another device's typing on local calendar `dates`, or all of
   * it, up to the moment of the call (see
   * src-tauri/crates/pipette-typing-analytics/src/device_delete.rs). */
  typingAnalyticsDeleteDeviceData(uid: string, machineHash: string, dates: string[] | 'all'): Promise<{ success: boolean; error?: string }>
  typingAnalyticsExport(uid: string, dates: string[]): Promise<{ written: number; cancelled: boolean }>
  typingAnalyticsImport(): Promise<TypingAnalyticsImportResult>

  // App Config
  appConfigGetAll(): Promise<AppConfig>
  appConfigSet(key: string, value: unknown): Promise<void>
  /** The folder the Debug Mode log files are written to. */
  appConfigLogDir(): Promise<string>

  // Sync
  syncAuthStart(): Promise<SyncOperationResult>
  syncAuthStatus(): Promise<SyncAuthStatus>
  syncAuthSignOut(): Promise<SyncOperationResult>
  syncExecute(direction: 'download' | 'upload', scope?: SyncScope): Promise<SyncOperationResult>
  syncSetPassword(password: string): Promise<SyncOperationResult>
  syncChangePassword(newPassword: string): Promise<SyncOperationResult>
  syncReplacePassword(password: string): Promise<SyncOperationResult>
  syncPasswordChangeStatus(): Promise<PasswordChangeStatus>
  syncPasswordChangeResume(): Promise<SyncOperationResult>
  syncPasswordChangeRevert(): Promise<SyncOperationResult>
  syncPasswordChangeAbandon(): Promise<SyncOperationResult>
  syncPasswordChangeDeleteUndecryptable(fileIds: string[]): Promise<PasswordChangeDeleteResult>
  syncPasswordChangeLockStatus(): Promise<PasswordChangeLockStatus | null>
  syncPasswordChangeReleaseLocks(): Promise<SyncOperationResult>
  syncResetTargets(targets: SyncResetTargets): Promise<SyncOperationResult>
  syncPasswordStatus(): Promise<StoredPasswordStatus>
  syncValidatePassword(password: string): Promise<PasswordStrength>
  syncOnProgress(callback: (progress: SyncProgress) => void): () => void
  syncHasPendingChanges(): Promise<boolean>
  syncListUndecryptable(): Promise<UndecryptableFile[]>
  syncScanRemote(): Promise<SyncDataScanResult>
  syncFetchRemoteBundle(syncUnit: string): Promise<unknown>
  syncDeleteFiles(fileIds: string[]): Promise<{ success: boolean; error?: string }>
  syncListTrash(): Promise<SyncTrashListResult>
  syncRestoreTrash(fileId: string): Promise<SyncOperationResult>
  syncDeleteTrash(fileIds: string[]): Promise<SyncTrashDeleteResult>
  syncCheckPasswordExists(): Promise<boolean>
  syncAnalyticsNow(uid: string): Promise<boolean>
  /** Drive's sync-format status as last checked; null when unknown or
   *  signed out. Never rejects. */
  syncFormatStatus(): Promise<SyncFormatStatus | null>
  /** Every later change of `syncFormatStatus`'s value; null once forgotten (sign-out, sign-in). */
  syncOnFormatStatusChanged(callback: (status: SyncFormatStatus | null) => void): () => void
  syncOnPendingChange(callback: (pending: boolean) => void): () => void
  /** A sync merge rewrote this unit's local files (e.g. `favorites/macro`, `keyboards/{uid}/snapshots`). */
  syncOnUnitApplied(callback: (syncUnit: string) => void): () => void

  // Language Store
  langList(provider?: string): Promise<LanguageListEntry[]>
  langGet(name: string, provider?: string): Promise<unknown>
  langDownload(name: string, provider?: string): Promise<{ success: boolean; error?: string }>
  langDelete(name: string, provider?: string): Promise<{ success: boolean; error?: string }>
  checkTypingDatasetUpdate(provider?: string): Promise<{ provider: string; updateAvailable: boolean }>
  updateTypingDataset(provider?: string): Promise<{ provider: string; changed: boolean; fromVersion: string; toVersion?: string }>

  // Aozora Bunko catalog import
  aozoraImport(workId: string): Promise<AozoraImportResult>

  // Data management
  listStoredKeyboards(): Promise<StoredKeyboardInfo[]>
  /** Record a keyboard's display name on connect, only when it has none yet
   * (never overwrites a user-set name). No-op for empty uid/name. */
  keyboardMetaNameIfMissing(uid: string, name: string): Promise<void>
  resetKeyboardData(uid: string): Promise<{ success: boolean; error?: string }>
  resetLocalTargets(targets: LocalResetTargets): Promise<{ success: boolean; error?: string }>
  exportLocalData(): Promise<{ success: boolean; error?: string }>
  importLocalData(): Promise<ImportLocalDataResult>

  // Hub
  hubUploadPost(params: HubUploadPostParams): Promise<HubUploadResult>
  hubUploadPrivatePost(params: HubPrivateUploadPostParams): Promise<HubPrivateUploadResult>
  hubDeletePrivatePost(kind: HubPrivateKind, id: string): Promise<HubDeleteResult>
  hubUpdatePost(params: HubUpdatePostParams): Promise<HubUploadResult>
  hubPatchPost(params: HubPatchPostParams): Promise<HubDeleteResult>
  hubDeletePost(postId: string): Promise<HubDeleteResult>
  hubFetchMyPosts(params?: HubFetchMyPostsParams): Promise<HubFetchMyPostsResult>
  hubFetchMyKeyboardPosts(keyboardName: string): Promise<HubFetchMyKeyboardPostsResult>
  hubFetchAuthMe(): Promise<HubUserResult>
  hubPatchAuthMe(displayName: string): Promise<HubUserResult>
  hubSetAuthDisplayName(displayName: string | null): Promise<void>
  hubGetOrigin(): Promise<string>

  // Notification
  notificationFetch(): Promise<NotificationFetchResult>

  // Shell
  openExternal(url: string): Promise<void>

  // In-app update
  updateCheck(): Promise<UpdateCheckResult>
  updateInstall(version: string): Promise<UpdateInstallResult>
  updateTakeFailure(): Promise<UpdateFailure | null>
  updateOnProgress(callback: (progress: UpdateProgress) => void): () => void

  // Snapshot Store extensions
  snapshotStoreSetHubPostId(uid: string, entryId: string, hubPostId: string | null): Promise<{ success: boolean; error?: string }>
  snapshotStoreSetHubPrivate(uid: string, entryId: string, link: HubPrivateLink | null): Promise<{ success: boolean; error?: string }>

  // Hub Feature posts (favorites)
  hubUploadFavoritePost(params: HubUploadFavoritePostParams): Promise<HubUploadResult>
  hubUploadPrivateFavoritePost(params: HubPrivateUploadFavoritePostParams): Promise<HubPrivateUploadResult>
  hubUpdateFavoritePost(params: HubUpdateFavoritePostParams): Promise<HubUploadResult>

  // Hub Analytics posts
  hubUploadAnalyticsPost(params: HubUploadAnalyticsPostParams): Promise<HubUploadResult>
  hubUploadPrivateAnalyticsPost(params: HubPrivateUploadAnalyticsPostParams): Promise<HubPrivateUploadResult>
  hubUpdateAnalyticsPost(params: HubUpdateAnalyticsPostParams): Promise<HubUploadResult>
  hubPreviewAnalyticsPost(params: HubPreviewAnalyticsPostParams): Promise<{ success: boolean; preview?: HubAnalyticsPreview; error?: string }>

  // i18n language pack store
  i18nPackList(): Promise<I18nPackStoreResult<I18nPackMeta[]>>
  i18nPackGet(id: string): Promise<I18nPackStoreResult<I18nPackRecord>>
  i18nPackRename(id: string, newName: string): Promise<I18nPackStoreResult<I18nPackMeta>>
  i18nPackSetEnabled(id: string, enabled: boolean): Promise<I18nPackStoreResult<I18nPackMeta>>
  /** Stores a recomputed coverage on the meta without moving any clock,
   *  only while the meta's body clock is still `measuredBodyClock`. */
  i18nPackRefreshCoverage(id: string, values: { matchedBaseVersion: string; coverage: { totalKeys: number; coveredKeys: number }; measuredBodyClock: string }): Promise<I18nPackStoreResult<I18nPackMeta>>
  i18nPackDelete(id: string): Promise<I18nPackStoreResult<void>>
  i18nPackSetHubPostId(id: string, hubPostId: string | null, uploaderName?: string, hubUpdatedAt?: string): Promise<I18nPackStoreResult<I18nPackMeta>>
  i18nPackHasName(name: string, excludeId?: string): Promise<I18nPackStoreResult<boolean>>
  /** Persist a manual drag/sort order for the active packs. Built-in
   *  English is not a store entry and is never part of `orderedIds`. */
  i18nPackReorder(orderedIds: string[]): Promise<I18nPackStoreResult<void>>
  i18nPackImport(): Promise<I18nPackImportDialogResult>
  i18nPackImportApply(raw: unknown, options?: I18nPackImportApplyOptions): Promise<I18nPackStoreResult<I18nPackMeta>>
  i18nPackExport(id: string): Promise<I18nPackStoreResult<{ filePath: string }>>
  /** Subscribe to main-process pack-store change broadcasts (e.g.
   *  startup auto-update applied a Hub-side update). The callback is
   *  invoked with no arguments — consumers should call
   *  `i18nPackList()` to read the fresh state. Returns an unsubscribe
   *  function. */
  i18nPackHubTimestamps(ids: string[]): Promise<I18nPackStoreResult<HubI18nPackTimestampsResponse>>
  i18nPackOnChanged(callback: () => void): () => void

  // Theme pack store
  themePackList(): Promise<ThemePackStoreResult<ThemePackMeta[]>>
  themePackGet(id: string): Promise<ThemePackStoreResult<ThemePackRecord>>
  themePackRename(id: string, newName: string): Promise<ThemePackStoreResult<ThemePackMeta>>
  themePackDelete(id: string): Promise<ThemePackStoreResult<void>>
  themePackSetHubPostId(id: string, hubPostId: string | null, uploaderName?: string, hubUpdatedAt?: string): Promise<ThemePackStoreResult<ThemePackMeta>>
  themePackHasName(name: string, excludeId?: string): Promise<ThemePackStoreResult<boolean>>
  /** Persist a manual drag/sort order for the active packs. The
   *  built-in System/Light/Dark selector bar is not a store entry and
   *  is never part of `orderedIds`. */
  themePackReorder(orderedIds: string[]): Promise<ThemePackStoreResult<void>>
  themePackImport(): Promise<ThemePackImportDialogResult>
  themePackImportApply(raw: unknown, options?: ThemePackImportApplyOptions): Promise<ThemePackStoreResult<ThemePackMeta>>
  themePackExport(id: string): Promise<ThemePackStoreResult<{ filePath: string }>>
  themePackHubTimestamps(ids: string[]): Promise<ThemePackStoreResult<HubThemePackTimestampsResponse>>
  themePackOnChanged(callback: () => void): () => void

  // Hub theme posts
  hubListThemePosts(params?: HubThemeListParams): Promise<{ success: boolean; data?: HubThemeListResponse; error?: string }>
  hubDownloadThemePost(postId: string): Promise<{ success: boolean; data?: HubThemePackBody; error?: string }>
  hubUploadThemePost(params: HubUploadThemePostParams): Promise<HubUploadResult>
  hubUpdateThemePost(params: HubUpdateThemePostParams): Promise<HubUploadResult>
  hubDeleteThemePost(postId: string, localPackId?: string): Promise<HubDeleteResult>

  // Hub i18n posts
  hubListI18nPosts(params?: HubI18nListParams): Promise<{ success: boolean; data?: HubI18nListResponse; error?: string }>
  hubDownloadI18nPost(postId: string): Promise<{ success: boolean; data?: HubI18nExportV1; error?: string }>
  hubUploadI18nPost(params: HubUploadI18nPostParams): Promise<HubUploadResult>
  hubUpdateI18nPost(params: HubUpdateI18nPostParams): Promise<HubUploadResult>
  hubDeleteI18nPost(postId: string, localPackId?: string): Promise<HubDeleteResult>

  // Favorite Store extensions
  favoriteStoreSetHubPostId(type: FavoriteType, entryId: string, hubPostId: string | null): Promise<{ success: boolean; error?: string }>
  favoriteStoreSetHubPrivate(type: FavoriteType, entryId: string, link: HubPrivateLink | null): Promise<{ success: boolean; error?: string }>

  // Analyze Filter Store extensions
  analyzeFilterStoreSetHubPostId(uid: string, entryId: string, hubPostId: string | null): Promise<{ success: boolean; error?: string }>
  analyzeFilterStoreSetHubPrivate(uid: string, entryId: string, link: HubPrivateLink | null): Promise<{ success: boolean; error?: string }>

  // Window management
  setWindowCompactMode(enabled: boolean, compactSize?: { width: number; height: number }): Promise<{ width: number; height: number } | null>
  setWindowAspectRatio(ratio: number): Promise<void>
  setWindowAlwaysOnTop(enabled: boolean): Promise<void>
  setWindowOpacity(opacity: number): Promise<void>
  setWindowMinSize(width: number, height: number): Promise<void>
  isAlwaysOnTopSupported(): Promise<boolean>
  setWindowZoom(zoom: number): Promise<void>
  windowShow(): Promise<boolean>
  windowHide(): Promise<void>
  windowStartedHidden(): Promise<boolean>
  windowIsVisible(): Promise<boolean>
  onWindowVisibilityChanged(callback: (visible: boolean) => void): () => void

  // Tray status
  trayStatusUpdate(status: TrayStatus): Promise<void>

  // MCP bridge
  mcpRespond(id: number, response: McpResponse): Promise<void>
  mcpStatus(): Promise<McpStatus>
  mcpInstallSidecar(): Promise<McpInstallResult>
  /** Saves a backup of `uid` (the newest 10 are kept, on this machine only). */
  mcpBackupSave(uid: string, json: string, label: string): Promise<McpBackupResult>
  /** The backups of `uid`, newest first. */
  mcpBackupList(uid: string): Promise<McpBackupResult>
  /** The serialized keyboard a backup holds, as `data`. */
  mcpBackupLoad(uid: string, id: string): Promise<McpBackupResult>
  mcpOnRequest(callback: (request: McpRequest) => void): () => void
  /** The bridge answered request `id` without the page (timed out, its
   *  client gone, MCP turned off): the page stops working on it. */
  mcpOnCancel(callback: (id: number) => void): () => void
}

/** Connected-keyboard name and REC keystroke-counter state reported by
 * the renderer to the tray. Purely display data — declared once here so
 * the renderer hook and the shim member share one shape. */
export interface TrayStatus {
  keyboardName: string | null
  recording: boolean
  count: number
  /** Rolling keystrokes-per-minute rate — keystrokes recorded in the last
   * 60 seconds. See useRecKeystrokeCounter for how it is computed. */
  kpm: number
}
