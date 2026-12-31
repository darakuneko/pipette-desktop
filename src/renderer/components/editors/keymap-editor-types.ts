// SPDX-License-Identifier: GPL-2.0-or-later

import type { KeyboardLayout, KleKey } from '../../../shared/kle/types'
import type { BasicViewType, SplitKeyMode } from '../../../shared/types/app-config'
import type { BulkKeyEntry, LiveKeymap } from '../../hooks/useKeyboard'
import type { MacroAction } from '../../../shared/macro'
import type { TapDanceEntry, ComboEntry, KeyOverrideEntry, AltRepeatKeyEntry, DeviceInfo } from '../../../shared/types/protocol'
import type { FavoriteType } from '../../../shared/types/favorite-store'
import type { KeyboardLayoutId } from '../../hooks/useKeyboardLayout'
import type { TypingTestResult, TypingTestMemory, TypingTestComparisonBaseline, TypingTestComparisonBaselines, ViewMatrixCell } from '../../../shared/types/pipette-settings'
import type { TypingTestConfig } from '../../typing-test/types'
import type { FavHubEntryResult } from './FavoriteHubActions'
import type { KeymapRewriteTable } from '../../../shared/keymap/keymap-apply'
import type { RemapKind } from '../keyboard/constants'
import type { TimelineHandoff } from '../../hooks/useRunTimelineHandoff'
import type { LayerPreviewSettings } from './LayerPreviewSettingsModal'

export const MIN_SCALE = 0.3
export const MAX_SCALE = 2.0

/** Where a "View Analytics" action was triggered, so the analytics page's
 * Back can return the user to the same place. */
export type AnalyticsOrigin = 'typingView' | 'typingTest' | 'editor'

/** Collapsed width of the layer list panel / toolbar column (3.125rem). */
export const PANEL_COLLAPSED_WIDTH = '3.125rem'

/** Maps KeyboardEvent.code to a resolved key when e.key is 'Process' (IME active). */
export const PROCESS_CODE_TO_KEY = new Map<string, string>([
  ['Space', ' '],
  ['Enter', 'Enter'],
  ['NumpadEnter', 'Enter'],
  ['Backspace', 'Backspace'],
])

export const EMPTY_KEYCODES = new Map<string, string>()
export const EMPTY_REMAPPED = new Set<string>()
export const EMPTY_ENCODER_KEYCODES = new Map<string, [string, string]>()

export type PopoverState =
  | { anchorRect: DOMRect; kind: 'key'; row: number; col: number; maskClicked: boolean }
  | { anchorRect: DOMRect; kind: 'encoder'; idx: number; dir: 0 | 1; maskClicked: boolean }

/** Result of `KeymapEditorHandle.applyKeymapRewrite`. */
export interface KeymapApplyResult {
  /** Number of keymap/encoder positions actually rewritten before any failure. */
  appliedCount: number
  /** Set when a write failed partway through. Positions already written
   *  (and already folded into the one undo-able batch entry) are not
   *  rolled back — Undo reverts them like any other edit. */
  error?: string
}

export interface KeymapEditorHandle {
  toggleMatrix: () => void
  toggleTypingTest: () => void
  matrixMode: boolean
  hasMatrixTester: boolean
  /** Bulk-rewrite every keymap/encoder position via `table`. Destructive
   *  one-shot: the moment any write actually lands, the undo/redo stacks
   *  are wiped instead of gaining a revertible batch entry — recovery is
   *  the user's own .vil/snapshot backup, not Undo. */
  applyKeymapRewrite: (table: KeymapRewriteTable) => Promise<KeymapApplyResult>
  /** Called by the footer's Key Labels select handler with the picked
   *  layout, right before it changes the layout, so the pick opens the
   *  pack tab (see `useKeymapPackTabs`). A layout restored from saved
   *  prefs never goes through here and leaves the tab alone. */
  notifyUserLayoutChange: (layout: string) => void
  /** Wipes the undo/redo stack in place, without touching the keymap itself.
   *  Called by the host (App.tsx) after a snapshot/layout-store restore or
   *  `.vil` import replaces the whole keymap out from under this same
   *  mounted editor instance — those flows keep the same uid and never
   *  empty the keymap, so KeymapEditor's own uid/keymap-size clear effect
   *  never fires on its own. */
  clearHistory: () => void
}

export interface KeymapEditorProps {
  keyboardUid?: string
  layout: KeyboardLayout | null
  layers: number
  currentLayer: number
  onLayerChange?: (layer: number) => void
  keymap: Map<string, number> // "layer,row,col" -> keycode
  encoderLayout: Map<string, number> // "layer,idx,dir" -> keycode
  encoderCount: number
  layoutOptions: Map<number, number>
  layoutLabels?: (string | string[])[]
  packedLayoutOptions?: number
  onSetLayoutOptions?: (options: number) => Promise<void>
  remapLabel?: (qmkId: string) => string
  isRemapped?: (qmkId: string) => boolean
  /** Which remap tint `isRemapped`-tinted keys use on the keymap surface
   *  (keymap pane + typing-test pane) — see `RemapKind` in
   *  `components/keyboard/constants.ts` and `useDevicePrefs.ts`'s
   *  `remapKind` for the gating logic. Applied as a pure CSS override
   *  (the `remap-simulated` class in `style.css`) on the single container
   *  that wraps the active keymap surface — it does NOT thread further
   *  into KeyboardPane/TypingTestPane/KeyboardWidget/KeyWidget/
   *  EncoderWidget, which only ever know `--key-label-remap` via
   *  `KEY_REMAP_COLOR`. Defaults to `'actual'`. */
  remapKind?: RemapKind
  /** Picker-only variant of `remapLabel` — identity for a pure
   *  QWERTY-permutation pack, same as `remapLabel` otherwise. Threaded
   *  ONLY to the picker surface (`TabbedKeycodes`, the key popover); the
   *  keymap legend itself keeps using `remapLabel` unconditionally. See
   *  `useDevicePrefs.ts` for the full rationale. */
  pickerRemapLabel?: (qmkId: string) => string
  /** `useKeyboard`'s `readKeymap`: the keycodes as of the last write that
   *  resolved, before the `keymap` / `encoderLayout` props catch up. Each
   *  write reads the keycodes it replaces through it. */
  readKeymap: () => LiveKeymap
  onSetKey: (layer: number, row: number, col: number, keycode: number) => Promise<void>
  onSetKeysBulk: (entries: BulkKeyEntry[]) => Promise<void>
  onSetEncoder: (layer: number, idx: number, dir: number, keycode: number) => Promise<void>
  rows?: number
  cols?: number
  getMatrixState?: () => Promise<number[]>
  unlocked?: boolean
  onUnlock?: (options?: { macroWarning?: boolean }) => void
  /** The app's unlock dialog is showing: the View Matrix modal closes so
   *  it does not hide the dialog (`use-view-matrix-modal.ts`). */
  unlockDialogOpen?: boolean
  tapDanceEntries?: TapDanceEntry[]
  onSetTapDanceEntry?: (index: number, entry: TapDanceEntry) => Promise<void>
  macroCount?: number
  macroBufferSize?: number
  /** False for a keyboard opened from a file: `macroBufferSize` is then only
   *  what its macros took there. */
  macroSizeKnown?: boolean
  macroBuffer?: number[]
  vialProtocol?: number
  parsedMacros?: MacroAction[][] | null
  onSaveMacros?: (buffer: number[], parsedMacros?: MacroAction[][]) => Promise<void>
  tapHoldSupported?: boolean
  mouseKeysSupported?: boolean
  magicSupported?: boolean
  graveEscapeSupported?: boolean
  autoShiftSupported?: boolean
  oneShotKeysSupported?: boolean
  comboSettingsSupported?: boolean
  supportedQsids?: Set<number>
  qmkSettingsGet?: (qsid: number) => Promise<number[]>
  qmkSettingsSet?: (qsid: number, data: number[]) => Promise<void>
  qmkSettingsReset?: () => Promise<void>
  onSettingsUpdate?: (qsid: number, data: number[]) => void
  autoAdvance?: boolean
  onAutoAdvanceChange?: (enabled: boolean) => void
  /** Auto Move order override, keyed by physical `"row,col"` — see
   *  `PipetteSettings.viewMatrix` (`pipette-settings.ts`). Also drives the View Matrix modal's
   *  effective-position display and editing. */
  viewMatrix?: Record<string, ViewMatrixCell>
  onViewMatrixChange?: (next: Record<string, ViewMatrixCell> | undefined, reset?: boolean) => void
  /** Shows the View Matrix wiring overlay (row/col wires + node dots) on
   *  the primary keymap surface and the View Matrix modal's keymap — see
   *  `PipetteSettings.viewMatrixWires` (`pipette-settings.ts`). */
  viewMatrixWires?: boolean
  onViewMatrixWiresChange?: (next: boolean) => void
  /** Auto Layer Preview: hovering a layer key or a layer number previews
   *  that layer — see `PipetteSettings.layerHoverPreview`
   *  (`pipette-settings.ts`) and the timing fields after it. Omitted means on with the default dwell, no
   *  auto-switch, and no Auto Layer Preview card in Settings / Import. */
  layerPreviewSettings?: LayerPreviewSettings
  /** Hovering a macro, Tap Dance, Combo, Key Override or Alt Repeat Key
   *  shows it in full — see
   *  `PipetteSettings.entryHoverPreview`. Only drives the Settings / Import
   *  toggle; the hover surfaces read the value from `EntryHoverPreviewContext`
   *  (`entry-hover-context.ts`). Omitted means on. */
  entryHoverPreview?: boolean
  onEntryHoverPreviewChange?: (enabled: boolean) => void
  basicViewType?: BasicViewType
  onBasicViewTypeChange?: (type: BasicViewType) => void
  splitKeyMode?: SplitKeyMode
  onSplitKeyModeChange?: (mode: SplitKeyMode) => void
  quickSelect?: boolean
  onQuickSelectChange?: (enabled: boolean) => void
  keyboardLayout?: KeyboardLayoutId
  onKeyboardLayoutChange?: (layout: KeyboardLayoutId) => void
  /** Display name of the active Key Label pack — labels the simulation
   *  tab's bottom button. Only read while `remapKind === 'simulated'`. */
  keymapPackName?: string
  /** Opens the Rewrite confirm modal for the pack currently active in
   *  `keyboardLayout` — wired to `useKeymapApplyPrompt().requestApply`.
   *  Called by the simulation tab's Apply button (layer-indicator row). */
  onRequestKeymapApply?: () => void
  /** Non-null while the Rewrite confirm modal should be open — mirrors
   *  `useKeymapApplyPrompt().pendingApply !== null`. */
  keymapApplyOpen?: boolean
  /** Display name shown in the confirm modal's title — mirrors
   *  `useKeymapApplyPrompt().pendingApply?.name`. */
  keymapApplyLabelName?: string
  /** True while the confirm apply is in flight — mirrors
   *  `useKeymapApplyPrompt().isApplying`. Disables the modal's buttons. */
  keymapApplyBusy?: boolean
  onKeymapApplyConfirm?: () => void
  onKeymapApplyCancel?: () => void
  /** Set after a partial-failure apply — mirrors
   *  `useKeymapApplyPrompt().applyError`. Shown near the Apply button. */
  keymapApplyError?: string | null
  onLock?: () => void
  /** Turns the footer Record toggle off. Used by the Security row's
   *  lock-confirm flow so REC never stays armed once the lock lands. */
  onTypingRecordDisarm?: () => void
  /** True once the device's unlock status has actually been read. Before
   *  that, `unlocked` is a locked-looking placeholder with no unlock-combo
   *  keys yet, so the Security row's Unlock button stays disabled to avoid
   *  opening the non-cancelable UnlockDialog with nothing to unlock with. */
  unlockStatusKnown?: boolean
  onMatrixModeChange?: (matrixMode: boolean, hasMatrixTester: boolean) => void
  onOpenLighting?: () => void
  comboEntries?: ComboEntry[]
  onOpenCombo?: (index: number) => void
  onSetComboEntry?: (index: number, entry: ComboEntry) => Promise<void>
  keyOverrideEntries?: KeyOverrideEntry[]
  onOpenKeyOverride?: (index: number) => void
  onSetKeyOverrideEntry?: (index: number, entry: KeyOverrideEntry) => Promise<void>
  altRepeatKeyEntries?: AltRepeatKeyEntry[]
  onOpenAltRepeatKey?: (index: number) => void
  onSetAltRepeatKeyEntry?: (index: number, entry: AltRepeatKeyEntry) => Promise<void>
  toolsExtra?: React.ReactNode
  dataPanel?: React.ReactNode
  onOverlayOpen?: () => void
  layerNames?: string[]
  onSetLayerName?: (layer: number, name: string) => void
  layerPanelOpen?: boolean
  onLayerPanelOpenChange?: (open: boolean) => void
  scale?: number
  onScaleChange?: (delta: number) => void
  keyEditorZoom?: number
  onKeyEditorZoomChange?: (zoom: number) => void
  typingTestMode?: boolean
  onTypingTestModeChange?: (enabled: boolean) => void
  onSaveTypingTestResult?: (result: TypingTestResult) => void
  onRenameTypingTestResult?: (date: string, name: string) => void
  onDeleteTypingTestResult?: (date: string) => void
  typingTestHistory?: TypingTestResult[]
  typingTestConfig?: TypingTestConfig
  typingTestMonkeytypeConfig?: TypingTestConfig
  typingTestLanguage?: string
  onTypingTestConfigChange?: (config: TypingTestConfig) => void
  onTypingTestLanguageChange?: (lang: string) => void
  typingTestViewOnly?: boolean
  onTypingTestViewOnlyChange?: (enabled: boolean) => void
  typingTestViewOnlyWindowSize?: { width: number; height: number }
  onTypingTestViewOnlyWindowSizeChange?: (size: { width: number; height: number }) => void
  typingTestViewOnlyAlwaysOnTop?: boolean
  onTypingTestViewOnlyAlwaysOnTopChange?: (enabled: boolean) => void
  typingTestViewOnlyOpacity?: number
  onTypingTestViewOnlyOpacityChange?: (opacity: number) => void
  typingTestMemory?: TypingTestMemory
  onTypingTestMemoryChange?: (memory: TypingTestMemory | undefined) => void
  typingTestDisplayLines?: number
  typingTestFontSize?: number
  onTypingTestDisplayLinesChange?: (lines: number) => void
  onTypingTestFontSizeChange?: (px: number) => void
  typingTestHideKeymap?: boolean
  typingTestHideStatsRow?: boolean
  typingTestHideControls?: boolean
  typingTestSaveUnnamed?: boolean
  typingTestComparisonBaselines?: TypingTestComparisonBaselines
  onTypingTestHideKeymapChange?: (hidden: boolean) => void
  onTypingTestHideStatsRowChange?: (hidden: boolean) => void
  onTypingTestHideControlsChange?: (hidden: boolean) => void
  onTypingTestSaveUnnamedChange?: (enabled: boolean) => void
  onTypingTestComparisonBaselineChange?: (conditionKey: string, baseline: TypingTestComparisonBaseline) => void
  typingTestSettingsPanelOpen?: boolean
  onTypingTestSettingsPanelOpenChange?: (open: boolean) => void
  /** REC toggle — owned by the footer's Record button/modal
   *  (TypingRecordModal), not by this editor tree. Still read here so
   *  useInputModes' recording gate (`recordingActive`) can authorize
   *  ambient analytics wherever matrix frames flow. */
  typingRecordEnabled?: boolean
  /** Called once per matrix keystroke recorded while REC is active, so
   *  the host (App) can drive the tray's session keystroke count. See
   *  UseInputModesOptions.onRecKeystroke for the exact gating. */
  onRecKeystroke?: () => void
  /** AppConfig flag — true once the user has accepted the recording
   * disclosure. Read by useInputModes to gate the per-run raw keystroke
   * log; the consent flow itself (and persisting acceptance) lives
   * entirely in the footer's TypingRecordModal. */
  typingRecordingConsentAccepted?: boolean
  /** Window length in minutes for the typing-view heatmap overlay and its
   * legend text. The value itself (and its editor, the footer's
   * TypingRecordModal) lives in AppConfig. */
  typingHeatmapWindowMin?: number
  /** Called when "View Analytics" is triggered from the compact Typing
   * View popover (`'typingView'`). KeymapEditor forwards to the App
   * shell, which swaps to the analytics page and remembers the origin
   * so Back returns there. */
  onViewAnalytics?: (origin: AnalyticsOrigin) => void
  /** Analyze -> Typing Test "open timeline" handoff (consume-once),
   * forwarded to TypingTestPane -> HistoryToggle. */
  timelineHandoff?: TimelineHandoff | null
  /** Reports whether an editor typing test is mid-run, so the host (App)
   * can disable the StatusBar's "View Analytics" button mid-run. */
  onTypingTestRunningChange?: (running: boolean) => void
  /** TAPPING_TERM (ms) from the keyboard's QMK settings. Forwarded to
   * useTypingTest so masked-key tap/hold classification uses the same
   * timeout QMK itself enforces. */
  tappingTermMs?: number
  deviceName?: string
  isDummy?: boolean
  onExportLayoutPdfAll?: () => void
  onExportLayoutPdfCurrent?: () => void
  // Hub favorite props (forwarded to TapDanceModal / MacroModal)
  favHubOrigin?: string
  favHubNeedsDisplayName?: boolean
  favHubUploading?: string | null
  favHubUploadResult?: FavHubEntryResult | null
  onFavUploadToHub?: (type: FavoriteType, entryId: string) => void
  onFavUpdateOnHub?: (type: FavoriteType, entryId: string) => void
  onFavRemoveFromHub?: (type: FavoriteType, entryId: string) => void
  onFavRenameOnHub?: (entryId: string, hubPostId: string, newLabel: string) => void
  /** List of currently detected HID devices (for device probe picker) */
  devices?: DeviceInfo[]
  /** Currently connected (primary) device info */
  connectedDevice?: DeviceInfo | null
  /** Notify parent when device list browsing state changes (for polling control) */
  onDeviceListActiveChange?: (active: boolean) => void
}

// Layout picker (the picker "Keyboard" tab) data shapes — hoisted here so
// LayoutPickerContent and useLayoutPicker share them without a type-only
// import cycle between the two sibling modules.
export interface PickerFileDataShape {
  layout: KeyboardLayout
  keymap: Map<string, number>
  layers: number
  encoderKeycodes: Map<string, [string, string]>
  layoutOptions: Map<number, number>
  name: string
  layerNames?: string[]
  uid?: string
}
export type PickerFileData = PickerFileDataShape | null

export interface PickerData {
  keys: KleKey[]
  keycodes: Map<string, string>
  encoderKeycodes: Map<string, [string, string]>
  remapped: Set<string>
  layoutOpts: Map<number, number>
  totalLayers: number
  names?: string[]
}
