// SPDX-License-Identifier: GPL-2.0-or-later

import { useState, useCallback, useRef, useEffect } from 'react'
import { emptyState } from './keyboard-types'
import type { BootGuardRef, KeyboardState, LiveKeymap } from './keyboard-types'
import { useKeyboardReload } from './useKeyboardReload'
import { useKeyboardLoaders } from './useKeyboardLoaders'
import { useKeyboardSetters } from './useKeyboardSetters'
import { useKeyboardLighting } from './useKeyboardLighting'
import { useKeyboardPersistence } from './useKeyboardPersistence'

export type { BulkKeyEntry, KeyboardState, LiveKeymap } from './keyboard-types'
export { BulkKeyWriteError } from './keyboard-types'

export function useKeyboard() {
  const [state, setState] = useState<KeyboardState>(emptyState())
  const stateRef = useRef(state)
  stateRef.current = state
  const [activityCount, setActivityCount] = useState(0)
  const bumpActivity = useCallback(() => setActivityCount((c) => c + 1), [])
  // Baseline QMK settings snapshot for pipette-file reset (captured at load time)
  const qmkSettingsBaselineRef = useRef<Record<string, number[]>>({})
  const saveLayerNamesRef = useRef<((names: string[]) => void) | null>(null)

  const refs = { stateRef, qmkSettingsBaselineRef, saveLayerNamesRef }

  // Boot guard: Promise-based unlock gate for QK_BOOT writes
  const bootGuardRef = useRef<BootGuardRef>({ onUnlock: null })
  const unlockPromiseRef = useRef<{
    promise: Promise<void>
    resolve: () => void
    reject: (reason?: unknown) => void
  } | null>(null)

  const waitForUnlock = useCallback((): Promise<void> => {
    if (!unlockPromiseRef.current) {
      let resolve!: () => void
      let reject!: (reason?: unknown) => void
      const promise = new Promise<void>((res, rej) => { resolve = res; reject = rej })
      unlockPromiseRef.current = { promise, resolve, reject }
    }
    return unlockPromiseRef.current.promise
  }, [])

  const rejectPendingUnlock = useCallback(() => {
    if (unlockPromiseRef.current) {
      unlockPromiseRef.current.reject(new Error('Unlock cancelled'))
      unlockPromiseRef.current = null
    }
  }, [])

  useEffect(() => {
    if (state.unlockStatus.unlocked && unlockPromiseRef.current) {
      unlockPromiseRef.current.resolve()
      unlockPromiseRef.current = null
    }
  }, [state.unlockStatus.unlocked])

  // Reject dangling unlock promise on unmount to prevent leaks
  useEffect(() => {
    return () => {
      if (unlockPromiseRef.current) {
        unlockPromiseRef.current.reject(new Error('Unmounted'))
        unlockPromiseRef.current = null
      }
    }
  }, [])

  const setBootGuardUnlock = useCallback((cb: () => void) => {
    bootGuardRef.current.onUnlock = cb
  }, [])

  /** Shows the unlock dialog the boot guard uses (App registers it). */
  const requestUnlock = useCallback(() => {
    bootGuardRef.current.onUnlock?.()
  }, [])

  /** The keymap as of the last write that resolved: a write puts what it
   *  landed into `stateRef` at once (`useKeyboardSetters.ts`), before React
   *  renders it into `state`. Any other change (reload, keyboard switch)
   *  reaches `stateRef` with the render that shows it. */
  const readKeymap = useCallback((): LiveKeymap => stateRef.current, [])

  /** The unlock a connect has to wait for. */
  const finishUnlock = useCallback((): Promise<void> => {
    const unlocked = waitForUnlock()
    requestUnlock()
    return unlocked
  }, [waitForUnlock, requestUnlock])

  const { reload } = useKeyboardReload(setState, refs, finishUnlock)
  const { loadDummy, loadPipetteFile } = useKeyboardLoaders(setState, refs)
  const {
    setKey, setKeysBulk, setEncoder, setLayoutOptions, setMacroBuffer, pendingMacroWrites,
    setTapDanceEntry, setComboEntry, setKeyOverrideEntry, setAltRepeatKeyEntry,
    setLayerName, setSaveLayerNamesCallback, replaceLayerNamesFromSync,
  } = useKeyboardSetters(setState, stateRef, bumpActivity, saveLayerNamesRef, bootGuardRef, waitForUnlock)
  const {
    setBacklightBrightness, setBacklightEffect,
    setRgblightBrightness, setRgblightEffect, setRgblightEffectSpeed, setRgblightColor,
    setVialRGBMode, setVialRGBSpeed, setVialRGBColor, setVialRGBBrightness, setVialRGBHSV, setVialRGB,
    updateQmkSettingsValue,
  } = useKeyboardLighting(setState, stateRef, bumpActivity)
  const {
    serialize, serializeVialGui, applyDefinition, applyVilFile,
    reset: resetState, refreshUnlockStatus: readUnlockStatus,
    pipetteFileQmkSettingsGet, pipetteFileQmkSettingsSet, pipetteFileQmkSettingsReset,
  } = useKeyboardPersistence(setState, refs, bumpActivity, bootGuardRef, waitForUnlock)

  // What waits for the unlock belongs to the keyboard being reset.
  const reset = useCallback(() => {
    rejectPendingUnlock()
    resetState()
  }, [rejectPendingUnlock, resetState])

  // Layer names of a dummy keyboard or of an open `.pipette` file stay with
  // it: saving them would write the settings of the real keyboard that has
  // its uid.
  const setLiveSaveLayerNamesCallback = useCallback((save: (names: string[]) => void) => {
    setSaveLayerNamesCallback((names) => {
      if (!stateRef.current.isDummy) save(names)
    })
  }, [setSaveLayerNamesCallback])

  // A pending wait settles only when `unlockStatus.unlocked` turns true, so a
  // status that cannot be read would leave it, and the write waiting on it,
  // pending for good: reject it instead.
  const refreshUnlockStatus = useCallback(async () => {
    if (!(await readUnlockStatus())) rejectPendingUnlock()
  }, [readUnlockStatus, rejectPendingUnlock])

  return {
    ...state,
    activityCount,
    reload,
    reset,
    refreshUnlockStatus,
    setBootGuardUnlock,
    requestUnlock,
    waitForUnlock,
    rejectPendingUnlock,
    loadDummy,
    loadPipetteFile,
    pipetteFileQmkSettingsGet,
    pipetteFileQmkSettingsSet,
    pipetteFileQmkSettingsReset,
    readKeymap,
    setKey,
    setKeysBulk,
    setEncoder,
    setLayoutOptions,
    setMacroBuffer,
    pendingMacroWrites,
    setTapDanceEntry,
    setComboEntry,
    setKeyOverrideEntry,
    setAltRepeatKeyEntry,
    setBacklightBrightness,
    setBacklightEffect,
    setRgblightBrightness,
    setRgblightEffect,
    setRgblightEffectSpeed,
    setRgblightColor,
    setVialRGBMode,
    setVialRGBSpeed,
    setVialRGBColor,
    setVialRGBBrightness,
    setVialRGBHSV,
    setVialRGB,
    serialize,
    serializeVialGui,
    applyDefinition,
    applyVilFile,
    updateQmkSettingsValue,
    setLayerName,
    setSaveLayerNamesCallback: setLiveSaveLayerNamesCallback,
    replaceLayerNamesFromSync,
  }
}
