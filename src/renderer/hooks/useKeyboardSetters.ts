// SPDX-License-Identifier: GPL-2.0-or-later

import { useCallback, useRef } from 'react'
import type {
  TapDanceEntry,
  ComboEntry,
  KeyOverrideEntry,
  AltRepeatKeyEntry,
} from '../../shared/types/protocol'
import { storableMacro, type MacroAction } from '../../shared/macro'
import type { BootGuardRef, BulkKeyEntry, SetState, KeyboardState, SaveLayerNames } from './keyboard-types'
import { BulkKeyWriteError } from './keyboard-types'
import { isResetKeycode } from '../../shared/keycodes/keycodes'
import { padMacroBuffer } from './pad-macro-buffer'

export function useKeyboardSetters(
  setState: SetState,
  stateRef: React.MutableRefObject<KeyboardState>,
  bumpActivity: () => void,
  saveLayerNamesRef: React.MutableRefObject<SaveLayerNames | null>,
  bootGuardRef: React.MutableRefObject<BootGuardRef>,
  waitForUnlock: () => Promise<void>,
) {
  // Shared by every write path that can include a reset keycode: if the
  // device is locked and at least one of `keycodes` is a reset keycode,
  // trigger the boot-guard prompt and wait for the unlock before writing
  // anything. A single-key call passes its one keycode; setKeysBulk passes
  // the whole entry list so the gate runs once for the batch instead of
  // per entry.
  const ensureUnlockedFor = useCallback(
    async (keycodes: number[]) => {
      if (stateRef.current.unlockStatus.unlocked === false && keycodes.some(isResetKeycode)) {
        bootGuardRef.current.onUnlock?.()
        await waitForUnlock()
      }
    },
    [stateRef, bootGuardRef, waitForUnlock],
  )

  const guardedCall = useCallback(
    async (keycode: number, fn: () => Promise<void>) => {
      await ensureUnlockedFor([keycode])
      await fn()
    },
    [ensureUnlockedFor],
  )

  // A write that landed goes into `stateRef` as well as the state, so a
  // read right after the write resolves (the keymap editor's next write
  // reads the keycode it replaces) sees it before the next render copies
  // the state into `stateRef` (`useKeyboard.ts`).
  const commitState = useCallback((update: (s: KeyboardState) => KeyboardState) => {
    stateRef.current = update(stateRef.current)
    setState(update)
    bumpActivity()
  }, [setState, stateRef, bumpActivity])

  /** Commits `entries` (or a landed prefix of them) into `state.keymap`. */
  const applyBulkKeymap = useCallback((entries: BulkKeyEntry[]) => {
    commitState((s) => {
      const newKeymap = new Map(s.keymap)
      for (const { layer, row, col, keycode } of entries) {
        newKeymap.set(`${layer},${row},${col}`, keycode)
      }
      return { ...s, keymap: newKeymap }
    })
  }, [commitState])

  const setKey = useCallback(
    async (layer: number, row: number, col: number, keycode: number) => {
      if (!stateRef.current.isDummy) {
        await guardedCall(keycode, () => window.vialAPI.setKeycode(layer, row, col, keycode))
      }
      applyBulkKeymap([{ layer, row, col, keycode }])
    },
    [stateRef, guardedCall, applyBulkKeymap],
  )

  // Invariant callers rely on: every failure of the non-dummy path below
  // (preflight unlock or a write mid-loop) rejects with a
  // `BulkKeyWriteError`, never a bare error. `shouldContinue`, when given,
  // is asked before each device write; false stops the loop there, with the
  // keys already written committed.
  const setKeysBulk = useCallback(
    async (entries: BulkKeyEntry[], options?: { shouldContinue?: () => boolean }) => {
      if (entries.length === 0) return
      if (!stateRef.current.isDummy) {
        // Preflight: a reset keycode on a locked device waits for the
        // unlock BEFORE anything is written, so a cancelled unlock fails
        // with nothing applied. Past this point the loop writes directly —
        // no entry needs an unlock wait of its own.
        try {
          await ensureUnlockedFor(entries.map(({ keycode }) => keycode))
        } catch (err) {
          throw new BulkKeyWriteError(0, err)
        }
        let appliedCount = 0
        try {
          for (const { layer, row, col, keycode } of entries) {
            if (options?.shouldContinue && !options.shouldContinue()) throw new Error('the write was stopped')
            await window.vialAPI.setKeycode(layer, row, col, keycode)
            appliedCount++
          }
        } catch (err) {
          if (appliedCount > 0) applyBulkKeymap(entries.slice(0, appliedCount))
          throw new BulkKeyWriteError(appliedCount, err)
        }
      }
      applyBulkKeymap(entries)
    },
    [stateRef, ensureUnlockedFor, applyBulkKeymap],
  )

  const setEncoder = useCallback(
    async (
      layer: number,
      idx: number,
      direction: number,
      keycode: number,
    ) => {
      if (!stateRef.current.isDummy) {
        await guardedCall(keycode, () => window.vialAPI.setEncoder(layer, idx, direction, keycode))
      }
      commitState((s) => {
        const newLayout = new Map(s.encoderLayout)
        newLayout.set(`${layer},${idx},${direction}`, keycode)
        return { ...s, encoderLayout: newLayout }
      })
    },
    [stateRef, guardedCall, commitState],
  )

  const setLayoutOptions = useCallback(async (options: number) => {
    if (!stateRef.current.isDummy) {
      await window.vialAPI.setLayoutOptions(options)
    }
    setState((s) => ({ ...s, layoutOptions: options }))
    bumpActivity()
  }, [setState, stateRef, bumpActivity])

  // Serializes macro writes: a call in flight — its save and, if that fails,
  // the write-back it triggers — always finishes before the next call's own
  // HID write starts. Two overlapping saves (e.g. the macro editor's Save
  // button pressed twice) would otherwise interleave their 28-byte chunk
  // writes, or an earlier call's write-back would land on the device after a
  // later call's save already succeeded.
  const macroWriteChainRef = useRef<Promise<void>>(Promise.resolve())
  // How many `setMacroBuffer` calls are currently queued on or running
  // through the chain above. A call queued while this is already nonzero
  // resumes its chain turn within a microtask or two of the call ahead of
  // it settling — well before `setState`'s effect reaches `stateRef`, which
  // only happens on this component's next render (`stateRef.current = state`
  // in useKeyboard.ts). `deviceMacroBufferRef` tracks what the device holds
  // independently of any render for exactly that case.
  const macroWritesInFlightRef = useRef(0)
  const deviceMacroBufferRef = useRef<number[]>([])

  /** Writes `buffer` over HID and, if that fails, best-effort restores what
   *  the device held before, padded/truncated to its real buffer length (see
   *  padMacroBuffer). The caller always sees the original error — a failed
   *  write-back only adds a log line, since the caller can't act differently
   *  on it and the device may simply be disconnected by then.
   *
   *  `chainWasIdle` is whether the chain was empty when this call queued.
   *  If so, no other call's write could have moved the device past
   *  `stateRef.current.macroBuffer` yet, so that's the buffer to restore.
   *  Otherwise a call ahead of this one in the chain already ran (and this
   *  one's own render may not have happened yet), so `deviceMacroBufferRef`
   *  — updated synchronously below, not on a render — is what actually
   *  reflects the device. */
  const writeMacroBufferToDevice = useCallback(async (buffer: number[], chainWasIdle: boolean) => {
    const previousBuffer = chainWasIdle ? stateRef.current.macroBuffer : deviceMacroBufferRef.current
    const previousSize = stateRef.current.macroBufferSize

    try {
      await window.vialAPI.setMacroBuffer(buffer)
      deviceMacroBufferRef.current = buffer
    } catch (err) {
      if (previousSize > 0) {
        const restored = padMacroBuffer(previousBuffer, previousSize)
        try {
          await window.vialAPI.setMacroBuffer(restored)
          deviceMacroBufferRef.current = restored
        } catch (writeBackErr) {
          console.error('[KB] macro buffer write-back failed:', writeBackErr)
        }
      }
      throw err
    }
  }, [stateRef])

  const setMacroBuffer = useCallback(async (buffer: number[], parsedMacros?: MacroAction[][]) => {
    if (!stateRef.current.isDummy) {
      const chainWasIdle = macroWritesInFlightRef.current === 0
      macroWritesInFlightRef.current++
      const write = macroWriteChainRef.current.then(() => writeMacroBufferToDevice(buffer, chainWasIdle))
      // The chain itself never rejects, so a failed write doesn't reject
      // every call queued behind it.
      macroWriteChainRef.current = write.catch(() => {})
      try {
        await write
      } finally {
        macroWritesInFlightRef.current--
      }
    }
    setState((s) => ({
      ...s,
      macroBuffer: buffer,
      parsedMacros: parsedMacros?.map((macro) => storableMacro(macro, s.vialProtocol)) ?? null,
    }))
    bumpActivity()
  }, [setState, stateRef, bumpActivity, writeMacroBufferToDevice])

  /** The macro writes queued or running, or null when there are none.
   *  `macroBuffer` shows a write only at the render after it resolves. */
  const pendingMacroWrites = useCallback(
    (): Promise<void> | null => (macroWritesInFlightRef.current > 0 ? macroWriteChainRef.current : null),
    [],
  )

  const setTapDanceEntry = useCallback(
    async (index: number, entry: TapDanceEntry) => {
      if (!stateRef.current.isDummy) {
        await window.vialAPI.setTapDance(index, entry)
      }
      setState((s) => {
        const entries = [...s.tapDanceEntries]
        entries[index] = entry
        return { ...s, tapDanceEntries: entries }
      })
      bumpActivity()
    },
    [setState, stateRef, bumpActivity],
  )

  const setComboEntry = useCallback(
    async (index: number, entry: ComboEntry) => {
      if (!stateRef.current.isDummy) {
        await window.vialAPI.setCombo(index, entry)
      }
      setState((s) => {
        const entries = [...s.comboEntries]
        entries[index] = entry
        return { ...s, comboEntries: entries }
      })
      bumpActivity()
    },
    [setState, stateRef, bumpActivity],
  )

  const setKeyOverrideEntry = useCallback(
    async (index: number, entry: KeyOverrideEntry) => {
      if (!stateRef.current.isDummy) {
        await window.vialAPI.setKeyOverride(index, entry)
      }
      setState((s) => {
        const entries = [...s.keyOverrideEntries]
        entries[index] = entry
        return { ...s, keyOverrideEntries: entries }
      })
      bumpActivity()
    },
    [setState, stateRef, bumpActivity],
  )

  const setAltRepeatKeyEntry = useCallback(
    async (index: number, entry: AltRepeatKeyEntry) => {
      if (!stateRef.current.isDummy) {
        await window.vialAPI.setAltRepeatKey(index, entry)
      }
      setState((s) => {
        const entries = [...s.altRepeatKeyEntries]
        entries[index] = entry
        return { ...s, altRepeatKeyEntries: entries }
      })
      bumpActivity()
    },
    [setState, stateRef, bumpActivity],
  )

  const setSaveLayerNamesCallback = useCallback((cb: SaveLayerNames) => {
    saveLayerNamesRef.current = cb
  }, [saveLayerNamesRef])

  // `setLayerName` builds the new list from `stateRef`, so
  // `replaceLayerNamesFromSync` writes `stateRef` as well as the state: a
  // rename right after a reload, before the next render, starts from the
  // reloaded names instead of saving the old ones back. The other direction
  // is covered by the reload itself (`use-device-prefs-reload.ts`), which
  // drops a read that a rename's save overlapped.
  const setLayerName = useCallback((layer: number, name: string) => {
    const names = [...stateRef.current.layerNames]
    while (names.length <= layer) names.push('')
    names[layer] = name
    saveLayerNamesRef.current?.(names, [layer])
    setState((s) => ({ ...s, layerNames: names }))
    bumpActivity()
  }, [setState, stateRef, bumpActivity, saveLayerNamesRef])

  /** Shows layer names a sync merge wrote for `uid`, padded to the layer
   *  count like the connect-time read. Not saved: they come from the file. */
  const replaceLayerNamesFromSync = useCallback((uid: string, stored: string[]) => {
    const current = stateRef.current
    if (current.uid !== uid) return
    const names = Array.from({ length: current.layers }, (_, i) => stored[i] ?? '')
    if (names.length === current.layerNames.length && names.every((n, i) => n === current.layerNames[i])) return
    stateRef.current = { ...current, layerNames: names }
    setState((s) => (s.uid === uid ? { ...s, layerNames: names } : s))
  }, [setState, stateRef])

  return {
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
    setLayerName,
    setSaveLayerNamesCallback,
    replaceLayerNamesFromSync,
  }
}
