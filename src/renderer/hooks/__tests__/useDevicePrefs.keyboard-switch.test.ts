// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom
//
// From one keyboard to another, joined as App.tsx joins the hooks: a change is
// saved to the keyboard it was made on, once that keyboard's preferences are
// applied, or nowhere for a dummy keyboard or a file without a uid.

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { renderHook, act } from '@testing-library/react'
import { useEffect } from 'react'
import { useKeyboard } from '../useKeyboard'
import { useDevicePrefs } from '../useDevicePrefs'
import { useDevicePrefsReloadLinks } from '../use-device-prefs-reload'
import { DEFAULT_APP_CONFIG } from '../../../shared/types/app-config'
import type { PipetteSettings, TypingTestResult } from '../../../shared/types/pipette-settings'
import { FakeFirmware, fakeFirmwareMembers, FAKE_DEFINITION } from './fake-vial-firmware'

const fake = vi.hoisted(() => ({ firmware: null as unknown as { exchange(report: Uint8Array): Uint8Array } }))

vi.mock('../../../tauri-shim/hid-transport', () => ({
  sendReceive: async (report: Uint8Array) => fake.firmware.exchange(report),
  send: async (report: Uint8Array) => { fake.firmware.exchange(report) },
}))
vi.mock('../useAppConfig', () => ({
  useAppConfig: () => ({ config: DEFAULT_APP_CONFIG, loading: false, set: vi.fn() }),
}))

const UID_A = '0xAAAA'
/** The uid the fake keyboard answers with. */
const UID_B = '0x0807060504030201'

const result = (date: string): TypingTestResult => ({
  date, wpm: 60, accuracy: 90, wordCount: 30, correctChars: 100, incorrectChars: 5, durationSeconds: 30,
})
const OF_A = result('2024-01-01T00:00:00.000Z')
const OF_B = result('2024-02-02T00:00:00.000Z')
const NEW = result('2024-03-03T00:00:00.000Z')

const originalVialAPI = window.vialAPI
let files: Record<string, PipetteSettings>

beforeEach(() => {
  const firmware = new FakeFirmware()
  fake.firmware = firmware
  const base = { _rev: 1 as const, keyboardLayout: 'qwerty', autoAdvance: true }
  files = {
    [UID_A]: { ...base, layerNames: [], typingTestResults: [OF_A] },
    [UID_B]: { ...base, layerNames: ['', 'Old'], typingTestResults: [OF_B] },
  }
  window.vialAPI = {
    ...fakeFirmwareMembers(),
    pipetteSettingsGet: async (uid: string) => structuredClone(files[uid] ?? null),
    pipetteSettingsPatch: async (uid: string, patch: Partial<PipetteSettings>) => {
      files[uid] = { ...(files[uid] ?? { ...base, layerNames: [] }), ...structuredClone(patch) }
      return { success: true }
    },
    pipetteSettingsEnsureDir: async () => ({ success: true }),
  } as unknown as typeof window.vialAPI
  vi.spyOn(console, 'warn').mockImplementation(() => {})
})

afterEach(() => {
  window.vialAPI = originalVialAPI
  vi.restoreAllMocks()
})

/** Keyboard A applied, then keyboard B read but its preferences not yet, as
 *  while the connect-time sync runs. */
async function connectBAfterA() {
  const rendered = renderHook(() => {
    const prefs = useDevicePrefs()
    const keyboard = useKeyboard()
    useEffect(() => {
      keyboard.setSaveLayerNamesCallback(prefs.setLayerNames)
    }, [keyboard.setSaveLayerNamesCallback, prefs.setLayerNames])
    useEffect(() => {
      prefs.followKeyboard(keyboard.uid)
    }, [keyboard.uid, prefs.followKeyboard])
    useDevicePrefsReloadLinks({
      devicePrefs: prefs,
      keyboardUid: keyboard.uid,
      liveKeyboard: !keyboard.isDummy,
      replaceLayerNamesFromSync: keyboard.replaceLayerNamesFromSync,
      typingTestMode: false,
    })
    return { prefs, keyboard }
  })
  const current = () => rendered.result.current
  await act(async () => { await current().prefs.applyDevicePrefs(UID_A) })
  const before = structuredClone(files[UID_A])
  await act(async () => { await current().keyboard.reload() })
  expect(current().keyboard.uid).toBe(UID_B)
  const applyB = () => act(async () => { await current().prefs.applyDevicePrefs(UID_B) })
  return { current, applyB, before }
}

describe('changes across a keyboard switch', () => {
  it('saves a rename made before the preferences of B, over what the sync brought', async () => {
    const { current, applyB, before } = await connectBAfterA()
    act(() => { current().keyboard.setLayerName(0, 'Base') })
    expect(files[UID_A]).toEqual(before)

    // The connect-time sync renames another layer of B.
    files[UID_B] = { ...files[UID_B], layerNames: ['', 'Synced'] }
    await applyB()

    expect(files[UID_B].layerNames).toEqual(['Base', 'Synced'])
    expect(current().keyboard.layerNames).toEqual(['Base', 'Synced'])
    expect(files[UID_A]).toEqual(before)
  })

  it('keeps a name cleared before the preferences of B', async () => {
    const { current, applyB } = await connectBAfterA()
    expect(current().keyboard.layerNames).toEqual(['', 'Old'])
    act(() => { current().keyboard.setLayerName(1, '') })
    await applyB()

    expect(files[UID_B].layerNames).toEqual(['', ''])
  })

  it('saves the layer names of a layout restored before the preferences of B', async () => {
    const { current, applyB, before } = await connectBAfterA()
    ;(fake.firmware as FakeFirmware).unlocked = true
    await act(async () => { await current().keyboard.refreshUnlockStatus() })
    const vil = { ...current().keyboard.serialize(), layerNames: ['Restored', 'Two'] }
    await act(async () => { await current().keyboard.applyVilFile(vil) })
    await applyB()

    expect(files[UID_B].layerNames).toEqual(['Restored', 'Two'])
    expect(files[UID_A]).toEqual(before)
  })

  it('saves other changes to B, adding a result to the results of B', async () => {
    const { current, applyB, before } = await connectBAfterA()
    act(() => {
      current().prefs.setKeymapScale(1.5)
      current().prefs.addTypingTestResult(NEW)
    })
    expect(files[UID_A]).toEqual(before)
    await applyB()

    expect(files[UID_B].keymapScale).toBe(1.5)
    expect(files[UID_B].typingTestResults).toEqual([NEW, OF_B])
    expect(current().prefs.typingTestResults).toEqual([NEW, OF_B])
    expect(files[UID_A]).toEqual(before)
  })

  it('saves nothing for a dummy keyboard opened after A or B', async () => {
    const { current, before } = await connectBAfterA()
    const beforeB = structuredClone(files[UID_B])
    act(() => { current().keyboard.reset() })
    act(() => { current().keyboard.loadDummy(FAKE_DEFINITION) })
    act(() => {
      current().prefs.setLayout('dvorak')
      current().keyboard.setLayerName(0, 'Dummy')
    })

    expect(files[UID_A]).toEqual(before)
    expect(files[UID_B]).toEqual(beforeB)
  })

  it('saves nothing for a file without a uid opened after A or B', async () => {
    const { current, applyB } = await connectBAfterA()
    await applyB()
    const saved = structuredClone(files)
    const vil = { ...current().keyboard.serialize(), uid: '' }
    act(() => { current().keyboard.reset() })
    act(() => { current().keyboard.loadPipetteFile(vil) })
    act(() => { current().prefs.setLayout('dvorak') })

    expect(files).toEqual(saved)
  })

  it('saves to B what was changed on it when it is left before its preferences', async () => {
    const { current, before } = await connectBAfterA()
    act(() => { current().keyboard.setLayerName(0, 'Base') })
    act(() => { current().keyboard.reset() })
    await act(async () => { await current().prefs.saveWaitingPrefs(UID_B) })

    expect(files[UID_B].layerNames).toEqual(['Base', 'Old'])
    expect(current().prefs.layerNames).not.toEqual(['Base', 'Old'])
    expect(files[UID_A]).toEqual(before)
  })

  it('keeps the stored results of B when it is opened again while what waits is being saved', async () => {
    const { current, applyB } = await connectBAfterA()
    act(() => { current().keyboard.setLayerName(0, 'Base') })
    act(() => { current().keyboard.reset() })
    let read!: () => void
    const get = window.vialAPI.pipetteSettingsGet
    window.vialAPI.pipetteSettingsGet = async (uid) => {
      await new Promise<void>((resolve) => { read = resolve })
      return get(uid)
    }
    let saving!: Promise<void>
    act(() => { saving = current().prefs.saveWaitingPrefs(UID_B) })
    window.vialAPI.pipetteSettingsGet = get
    await act(async () => { await current().keyboard.reload() })
    await act(async () => { read(); await saving })
    act(() => { current().prefs.addTypingTestResult(NEW) })
    await applyB()

    expect(files[UID_B].typingTestResults).toEqual([NEW, OF_B])
    expect(files[UID_B].layerNames).toEqual(['Base', 'Old'])
  })
})
