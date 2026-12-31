// SPDX-License-Identifier: GPL-2.0-or-later

import type React from 'react'
import type {
  KeyboardDefinition,
  TapDanceEntry,
  ComboEntry,
  KeyOverrideEntry,
  AltRepeatKeyEntry,
  DynamicEntryCounts,
  UnlockStatus,
} from '../../shared/types/protocol'
import type { MacroAction } from '../../shared/macro'
import type { KeyboardLayout } from '../../shared/kle/types'
import { EMPTY_UID, ECHO_DETECTED_MSG } from '../../shared/constants/protocol'

export interface BulkKeyEntry {
  layer: number
  row: number
  col: number
  keycode: number
}

export interface KeyboardState {
  loading: boolean
  loadingProgress: string
  connectionWarning: string | null
  isDummy: boolean
  viaProtocol: number
  vialProtocol: number
  uid: string
  definition: KeyboardDefinition | null
  layout: KeyboardLayout | null
  layers: number
  rows: number
  cols: number
  keymap: Map<string, number> // "layer,row,col" -> keycode
  encoderLayout: Map<string, number> // "layer,idx,dir" -> keycode
  encoderCount: number
  layoutOptions: number
  macroCount: number
  macroBufferSize: number
  macroBuffer: number[]
  parsedMacros: MacroAction[][] | null
  dynamicCounts: DynamicEntryCounts
  tapDanceEntries: TapDanceEntry[]
  comboEntries: ComboEntry[]
  keyOverrideEntries: KeyOverrideEntry[]
  altRepeatKeyEntries: AltRepeatKeyEntry[]
  unlockStatus: UnlockStatus
  // True once unlockStatus reflects a real device answer (or a forced
  // VIA-only/dummy/pipette-file unlocked state) rather than the initial
  // placeholder. A failed getUnlockStatus() leaves this false, so callers
  // must never treat "not known" as "confirmed locked".
  unlockStatusKnown: boolean
  // QMK Backlight
  backlightBrightness: number
  backlightEffect: number
  // QMK RGBlight
  rgblightBrightness: number
  rgblightEffect: number
  rgblightEffectSpeed: number
  rgblightHue: number
  rgblightSat: number
  // VialRGB
  vialRGBVersion: number
  vialRGBMaxBrightness: number
  vialRGBSupported: number[]
  vialRGBMode: number
  vialRGBSpeed: number
  vialRGBHue: number
  vialRGBSat: number
  vialRGBVal: number
  // QMK Settings
  supportedQsids: Set<number>
  // QMK Settings snapshot for .vil serialization
  qmkSettingsValues: Record<string, number[]>
  // Layer names (persisted per-UID, synced)
  layerNames: string[]
  // Bumped by `applyVilFile` after a restore that applied, or that failed
  // and could not be rolled back (the keyboard may be partly changed);
  // snapshot / layout store / .vil import all converge there. App.tsx
  // watches it to clear the keymap undo/redo history, and
  // `useKeymapApplyPrompt` to close a stray Keyboard Layout apply-confirm
  // modal — both things that KeymapEditor's own uid/keymap-size clear effect
  // misses when a restore keeps the same uid and leaves the keymap non-empty.
  // `reset()` (disconnect) carries the current value forward instead of
  // zeroing it via `emptyState()`; a reload (`useKeyboardReload.ts`) starts
  // from `emptyState()`, so the value can go back to 0. Consumers watch for
  // a plain change rather than an increase.
  keymapRestoreSeq: number
}

export function emptyState(): KeyboardState {
  return {
    loading: false,
    loadingProgress: '',
    connectionWarning: null,
    isDummy: false,
    viaProtocol: -1,
    vialProtocol: -1,
    uid: EMPTY_UID,
    definition: null,
    layout: null,
    layers: 0,
    rows: 0,
    cols: 0,
    keymap: new Map(),
    encoderLayout: new Map(),
    encoderCount: 0,
    layoutOptions: -1,
    macroCount: 0,
    macroBufferSize: 0,
    macroBuffer: [],
    parsedMacros: null,
    dynamicCounts: { tapDance: 0, combo: 0, keyOverride: 0, altRepeatKey: 0, featureFlags: 0 },
    tapDanceEntries: [],
    comboEntries: [],
    keyOverrideEntries: [],
    altRepeatKeyEntries: [],
    unlockStatus: { unlocked: false, inProgress: false, keys: [] },
    unlockStatusKnown: false,
    backlightBrightness: 0,
    backlightEffect: 0,
    rgblightBrightness: 0,
    rgblightEffect: 0,
    rgblightEffectSpeed: 0,
    rgblightHue: 0,
    rgblightSat: 0,
    vialRGBVersion: -1,
    vialRGBMaxBrightness: 255,
    vialRGBSupported: [],
    vialRGBMode: 0,
    vialRGBSpeed: 0,
    vialRGBHue: 0,
    vialRGBSat: 0,
    vialRGBVal: 0,
    supportedQsids: new Set(),
    qmkSettingsValues: {},
    layerNames: [],
    keymapRestoreSeq: 0,
  }
}

export function isEchoDetected(err: unknown): boolean {
  return err instanceof Error && err.message.includes(ECHO_DETECTED_MSG)
}

/** Thrown by `setKeysBulk` when it fails to complete a bulk key write —
 *  either the write loop stops partway through, or the preflight unlock
 *  wait for a reset keycode is cancelled before any write runs.
 *  `appliedCount` is how many of the caller's entries the device
 *  acknowledged (and therefore reflects in state) before the failure; a
 *  write whose response never comes back does not count, and a cancelled
 *  unlock wait leaves it at 0. The message mirrors the original failure,
 *  which is kept as `cause`. */
export class BulkKeyWriteError extends Error {
  readonly appliedCount: number

  constructor(appliedCount: number, cause: unknown) {
    super(cause instanceof Error ? cause.message : String(cause), { cause })
    this.name = 'BulkKeyWriteError'
    this.appliedCount = appliedCount
  }
}

export interface BootGuardRef {
  onUnlock: (() => void) | null
}

/** The keymap and encoder keycodes `useKeyboard`'s `readKeymap` returns. */
export type LiveKeymap = Pick<KeyboardState, 'keymap' | 'encoderLayout'>

export type SetState = React.Dispatch<React.SetStateAction<KeyboardState>>

export type ReloadResult =
  | { ok: true; uid: string }
  /** `cancelled`: a reload waiting for an unlock gave up because the keyboard
   *  was reset or read anew; there is nothing to report. */
  | { ok: false; reason: 'notVial' | 'loadFailed' | 'cancelled' }

/** Outcome of `applyVilFile`. `reason: 'macrosTooLarge'` means the file was
 *  refused before anything was written. `rolledBack` is only meaningful when
 *  `ok: false`: `true` means the pre-apply backup was written back to the
 *  device without a further HID error — not a guaranteed byte-exact
 *  restore; `false` means the restore write itself
 *  also failed — the device and the screen may now disagree, and the
 *  caller must tell the user rather than silently treating it as a normal
 *  load failure. */
export type ApplyVilResult =
  | { ok: true }
  | { ok: false; rolledBack: boolean }
  | { ok: false; reason: 'macrosTooLarge' }

/** Saves the layer names of the keyboard held; `edited` are the layers this
 *  change names. */
export type SaveLayerNames = (names: string[], edited: readonly number[]) => void

/** Maps a failed `applyVilFile` result to the i18n key describing why the
 *  file was refused or whether the device was restored. Every call site that surfaces an
 *  `ApplyVilResult` failure to the user (useFileIO, useLayoutStore) shares
 *  this instead of re-deriving the same ternary, so the keys can't
 *  drift out of sync between call sites. */
export function applyVilErrorKey(r: Extract<ApplyVilResult, { ok: false }>): 'error.applyRolledBack' | 'error.applyNotRolledBack' | 'error.macrosTooLarge' {
  if ('reason' in r) return 'error.macrosTooLarge'
  return r.rolledBack ? 'error.applyRolledBack' : 'error.applyNotRolledBack'
}

export interface KeyboardRefs {
  stateRef: React.MutableRefObject<KeyboardState>
  qmkSettingsBaselineRef: React.MutableRefObject<Record<string, number[]>>
  saveLayerNamesRef: React.MutableRefObject<SaveLayerNames | null>
}
