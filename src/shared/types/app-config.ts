// SPDX-License-Identifier: GPL-2.0-or-later

export interface WindowState {
  x: number
  y: number
  width: number
  height: number
}

export type ThemeMode = 'light' | 'dark' | 'system'
export type ThemeSelection = ThemeMode | `pack:${string}`
export type AutoLockMinutes = 10 | 20 | 30 | 40 | 50 | 60
export type BasicViewType = 'ansi' | 'iso' | 'jis' | 'list'
export type SplitKeyMode = 'split' | 'flat'

/** Window length options (minutes) for the typing-view heatmap. The
 * UI exposes 1, 2, 3 minutes for "reactive" overlays and then a 5-min
 * step up to an hour. Hits older than the window are dropped; inside
 * the window each per-poll delta decays smoothly so the colour fades
 * before it disappears. Kept as a string-literal tuple so the
 * renderer dropdown, the AppConfig value, and the test fixtures all
 * reference the same canonical list. */
export const TYPING_HEATMAP_WINDOW_OPTIONS = [
  1, 2, 3, 5, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55, 60,
] as const
export type TypingHeatmapWindowMin = typeof TYPING_HEATMAP_WINDOW_OPTIONS[number]

export const ZOOM_FACTOR_MIN = 50
export const ZOOM_FACTOR_MAX = 200
export const ZOOM_FACTOR_DEFAULT = 100

export function clampZoomFactor(raw: unknown): number {
  const n = typeof raw === 'number' && !Number.isNaN(raw) ? raw : ZOOM_FACTOR_DEFAULT
  return Math.max(ZOOM_FACTOR_MIN, Math.min(ZOOM_FACTOR_MAX, Math.round(n)))
}

/** USB identity of the most recently connected device. Reopening a
 * keyboard at launch needs this because the firmware `uid` alone cannot
 * locate a HID device to open — only vendorId/productId (and, when
 * available, serialNumber to disambiguate multiple identical boards)
 * can. Written by the renderer on successful connect, cleared (null) on
 * manual disconnect. */
export interface LastDeviceInfo {
  vendorId: number
  productId: number
  serialNumber?: string
  /** Path it was listed at, to choose between keyboards of one model. */
  path?: string
  /** Where it was plugged in (`DeviceInfo.place`), which chooses before the
   *  path does. */
  place?: string
}

export interface AppConfig {
  autoSync: boolean
  windowState?: WindowState
  theme: ThemeSelection
  currentKeyboardLayout: string
  defaultKeyboardLayout: string
  defaultAutoAdvance: boolean
  defaultLayerPanelOpen: boolean
  autoLockTime: AutoLockMinutes
  /** Internal language id. `'builtin:en'` for the bundled English pack
   * or `'pack:{packId}'` for a user-imported pack. Legacy values
   * (`'en'`, `'ja'`) are migrated on first load. */
  language?: string
  /** One-shot UX notice key. Surface a banner once, then the renderer
   * calls `app_config_set` with `null` to dismiss it. Currently only
   * `'ja-removed'` is emitted (during the bundled-ja → pack-only
   * migration) but the field stays open-ended for future migrations. */
  oneShotNotice?: 'ja-removed' | null
  hubEnabled: boolean
  lastNotificationSeen?: string
  defaultBasicViewType: BasicViewType
  defaultSplitKeyMode: SplitKeyMode
  defaultQuickSelect: boolean
  maxKeymapHistory: number
  typingHeatmapWindowMin: TypingHeatmapWindowMin
  /** True once the user has accepted the typing-analytics recording
   * disclosure. Gates the REC-tab "Start" button so the modal can
   * surface what the recorder collects vs what it does not. */
  typingRecordingConsentAccepted: boolean
  /** Whether to record the active application name alongside typing
   * data while REC is on. Resolved per flush in the main process — no
   * setInterval is spawned. When false the analytics aggregator
   * receives null and minute payloads carry appName=null. The Monitor
   * App tab in the typing view exposes the toggle; UI only enables
   * the toggle while REC is running. */
  typingMonitorAppEnabled: boolean
  /** UI zoom level as a percentage (50–200). Applied to the renderer
   * via webContents.setZoomFactor(zoomFactor / 100). */
  zoomFactor: number
  /** Start the app automatically when the user signs in to the OS. */
  autoLaunch: boolean
  /** Keep the app running in the system tray when the main window is
   * closed, instead of quitting. */
  trayResident: boolean
  /** Start the app with the main window hidden, resident in the tray.
   * Only honored while `trayResident` is enabled — a hidden window with
   * no tray icon to reopen it would be unreachable. The Settings UI
   * enforces this dependency (disables/clears the toggle when tray
   * residency is off). */
  startInTray: boolean
  /** Auto-reconnect the last-used keyboard at launch. Combined with the
   * per-uid viewMode restore, this also brings back the last screen the
   * user was on for that keyboard. Defaults to on. */
  restoreLastSession: boolean
  /** USB identity of the last successfully connected device, used by
   * `restoreLastSession` to reopen it at launch. */
  lastDevice?: LastDeviceInfo | null
  /** Settable via IPC like `lastDevice` (App.tsx writes it directly), but
   * exposes no Settings UI toggle — nothing for the user to turn on or
   * off. True once the app has successfully run a one-time `'packs'`-
   * scoped download (i18n + theme packs) after sync credentials became
   * ready — see `useDeviceLifecycle`'s first-sync seam. The poll merges
   * packs too, but only on its passes (the first about 15 s after launch,
   * then every 3 minutes); this pull brings the packs already on Drive in
   * at the first connect. Stays false on failure so the next launch
   * retries. */
  packsPulledOnce: boolean
  /** Debug Mode: write the app's log files (`<userData>/logs`). Off, the
   * log goes to stderr only and turning it off removes the files. Unset
   * means off: it has no stored default, since the defaults are the bytes
   * the 0.4 build's config store wrote. Per machine, not synced. */
  debugMode?: boolean
  /** The version the user chose to skip in the update modal ("Skip this
   * version"), as the manifest names it. The startup check does not offer
   * exactly that version again; a newer one is offered. Per machine, not
   * synced. */
  updateSkippedVersion?: string | null
  /** MCP integration: while on, the app listens on a local socket
   * (`<userData>/mcp/`) for the MCP sidecar. Unset means off: like
   * `debugMode` it has no stored default, so the config file keeps the
   * bytes the 0.4 build's store wrote. Per machine, not synced. */
  mcpEnabled?: boolean
  /** Write an MCP client's changes without asking in the approval modal
   * (the keyboard unlock is still asked). Unset means off, with no stored
   * default, as for `mcpEnabled`. Per machine, not synced. */
  mcpAutoApprove?: boolean
  /** Leave the auto-approve button and its checkbox out of the MCP approval
   * modal (`McpApprovalModal.tsx`). Unset means off, with no stored default,
   * as for `mcpEnabled`. Per machine, not synced. */
  mcpHideAutoApproveButton?: boolean
}

// src-tauri/crates/pipette-app-config/data/defaults.json copies the zoom
// range, SETTABLE_APP_CONFIG_KEYS and DEFAULT_APP_CONFIG; change both
// together (src/shared/__tests__/rust-data-copies.test.ts compares them).
export const SETTABLE_APP_CONFIG_KEYS: ReadonlySet<keyof AppConfig> = new Set([
  'autoSync',
  'theme',
  'currentKeyboardLayout',
  'defaultKeyboardLayout',
  'defaultAutoAdvance',
  'defaultLayerPanelOpen',
  'autoLockTime',
  'language',
  'oneShotNotice',
  'hubEnabled',
  'lastNotificationSeen',
  'defaultBasicViewType',
  'defaultSplitKeyMode',
  'defaultQuickSelect',
  'maxKeymapHistory',
  'typingHeatmapWindowMin',
  'typingRecordingConsentAccepted',
  'typingMonitorAppEnabled',
  'zoomFactor',
  'autoLaunch',
  'trayResident',
  'startInTray',
  'restoreLastSession',
  'lastDevice',
  'packsPulledOnce',
  'updateSkippedVersion',
  'debugMode',
  'mcpEnabled',
  'mcpAutoApprove',
  'mcpHideAutoApproveButton',
])

export const DEFAULT_APP_CONFIG: AppConfig = {
  autoSync: false,
  theme: 'system',
  currentKeyboardLayout: 'qwerty',
  defaultKeyboardLayout: 'qwerty',
  defaultAutoAdvance: true,
  defaultLayerPanelOpen: true,
  autoLockTime: 10,
  language: 'builtin:en',
  hubEnabled: false,
  defaultBasicViewType: 'ansi',
  defaultSplitKeyMode: 'split',
  defaultQuickSelect: false,
  maxKeymapHistory: 100,
  typingHeatmapWindowMin: 5,
  typingRecordingConsentAccepted: false,
  typingMonitorAppEnabled: true,
  zoomFactor: ZOOM_FACTOR_DEFAULT,
  autoLaunch: false,
  trayResident: false,
  startInTray: false,
  restoreLastSession: true,
  packsPulledOnce: false,
}
