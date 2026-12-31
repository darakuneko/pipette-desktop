// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom
//
// From keyboard A to keyboard B, joined as App.tsx joins the two hooks: until
// the preferences are B's, a layer rename on B must not be saved under A.

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { renderHook, act } from '@testing-library/react'
import { useEffect } from 'react'
import { useKeyboard } from '../useKeyboard'
import { useDevicePrefs } from '../useDevicePrefs'
import { DEFAULT_APP_CONFIG } from '../../../shared/types/app-config'
import { FakeFirmware, fakeFirmwareMembers } from './fake-vial-firmware'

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
const originalVialAPI = window.vialAPI
const patch = vi.fn()

beforeEach(() => {
  fake.firmware = new FakeFirmware()
  patch.mockReset().mockResolvedValue({ success: true })
  window.vialAPI = {
    ...fakeFirmwareMembers(),
    pipetteSettingsGet: vi.fn().mockResolvedValue(null),
    pipetteSettingsPatch: patch,
    pipetteSettingsEnsureDir: vi.fn().mockResolvedValue({ success: true }),
  } as unknown as typeof window.vialAPI
  vi.spyOn(console, 'warn').mockImplementation(() => {})
})

afterEach(() => {
  window.vialAPI = originalVialAPI
  vi.restoreAllMocks()
})

describe('layer rename across a keyboard switch', () => {
  it('saves under no other keyboard, and under the new one once its preferences are applied', async () => {
    const { result } = renderHook(() => {
      const devicePrefs = useDevicePrefs()
      const keyboard = useKeyboard()
      useEffect(() => {
        keyboard.setSaveLayerNamesCallback(devicePrefs.setLayerNames)
      }, [keyboard.setSaveLayerNamesCallback, devicePrefs.setLayerNames])
      return { devicePrefs, keyboard }
    })
    await act(async () => { await result.current.devicePrefs.applyDevicePrefs(UID_A) })
    await act(async () => { await result.current.keyboard.reload() })
    expect(result.current.keyboard.uid).toBe(UID_B)

    act(() => { result.current.keyboard.setLayerName(0, 'Of B') })

    expect(patch).not.toHaveBeenCalled()

    await act(async () => { await result.current.devicePrefs.applyDevicePrefs(UID_B) })
    expect(patch).toHaveBeenLastCalledWith(UID_B, expect.objectContaining({ layerNames: ['Of B', ''] }))
    act(() => { result.current.keyboard.setLayerName(0, 'Of B again') })

    expect(patch.mock.calls.map(([uid]) => uid)).toEqual([UID_B, UID_B])
    expect(patch).toHaveBeenLastCalledWith(UID_B, expect.objectContaining({ layerNames: ['Of B again', ''] }))
  })
})
