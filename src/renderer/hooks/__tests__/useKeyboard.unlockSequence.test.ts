// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom
//
// Connecting a keyboard that was left in an unlock sequence: it answers only
// the commands that identify it and finish the sequence, so it is read once
// the sequence is over.

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { renderHook, act } from '@testing-library/react'
import { useKeyboard } from '../useKeyboard'
import type { ReloadResult } from '../keyboard-types'
import { FakeFirmware, fakeFirmwareMembers } from './fake-vial-firmware'

const fake = vi.hoisted(() => ({ firmware: null as unknown as { exchange(report: Uint8Array): Uint8Array } }))

vi.mock('../../../tauri-shim/hid-transport', () => ({
  sendReceive: async (report: Uint8Array) => fake.firmware.exchange(report),
  send: async (report: Uint8Array) => { fake.firmware.exchange(report) },
}))

const originalVialAPI = window.vialAPI
let firmware: FakeFirmware

beforeEach(() => {
  firmware = new FakeFirmware()
  fake.firmware = firmware
  window.vialAPI = {
    ...fakeFirmwareMembers(),
    pipetteSettingsGet: vi.fn().mockResolvedValue(null),
  } as unknown as typeof window.vialAPI
  vi.spyOn(console, 'warn').mockImplementation(() => {})
  vi.spyOn(console, 'error').mockImplementation(() => {})
})

afterEach(() => {
  window.vialAPI = originalVialAPI
  vi.restoreAllMocks()
})

/** Lets the reload run until it ends or waits for the user. */
const settle = () => act(async () => { await new Promise((resolve) => setTimeout(resolve, 1_500)) })

/** Starts a reload; `prompts` counts the times it asked for the unlock dialog. */
async function startReload() {
  const rendered = renderHook(() => useKeyboard())
  const prompts = vi.fn()
  rendered.result.current.setBootGuardUnlock(prompts)
  const outcome: { result: ReloadResult | null } = { result: null }
  let reloading!: Promise<void>
  act(() => {
    reloading = rendered.result.current.reload().then((result) => { outcome.result = result })
  })
  await settle()
  return { ...rendered, prompts, outcome, reloading }
}

/** What the unlock dialog does once the keys are held. */
async function finishSequence(refresh: () => Promise<void>) {
  firmware.holdingKeys = true
  let poll: number[]
  do {
    poll = await window.vialAPI.unlockPoll()
  } while (poll[0] !== 1 || poll[1] !== 0)
  await refresh()
}

describe('useKeyboard reload of a keyboard left in an unlock sequence', () => {
  it.each([
    { name: 'locked', unlocked: false },
    { name: 'unlocked', unlocked: true },
  ])('asks for the unlock first and then reads the keymap ($name)', async ({ unlocked }) => {
    firmware.unlocked = unlocked
    firmware.inProgress = true
    const { result, prompts, outcome, reloading } = await startReload()

    if (prompts.mock.calls.length > 0) {
      // Waiting: the dialog has what it shows, and nothing is read yet.
      expect(outcome.result).toBeNull()
      expect(result.current.loading).toBe(true)
      expect(result.current.layout?.keys).toHaveLength(2)
      expect(result.current.unlockStatus.unlocked).toBe(false)
      await act(async () => { await finishSequence(result.current.refreshUnlockStatus) })
    }
    await act(async () => { await reloading })

    expect(result.current.layers).toBe(2)
    expect(result.current.keymap.size).toBe(4)
    expect(prompts).toHaveBeenCalledTimes(1)
    expect(outcome.result?.ok).toBe(true)
    expect(result.current.loading).toBe(false)
    expect(result.current.unlockStatus.unlocked).toBe(true)
  })

  it.each([
    { how: 'the dialog gives up', leave: 'rejectPendingUnlock' as const },
    { how: 'the keyboard is reset', leave: 'reset' as const },
  ])('fails the reload when $how', async ({ leave }) => {
    firmware.inProgress = true
    const { result, outcome, reloading } = await startReload()
    expect(outcome.result).toBeNull()

    await act(async () => {
      result.current[leave]()
      await reloading
    })

    expect(outcome.result).toEqual({ ok: false, reason: 'loadFailed' })
    expect(result.current.loading).toBe(false)
    expect(result.current.keymap.size).toBe(0)
  })

  it('reads a keyboard that is in no sequence at once', async () => {
    const { result, prompts, outcome, reloading } = await startReload()
    await act(async () => { await reloading })

    expect(prompts).not.toHaveBeenCalled()
    expect(outcome.result?.ok).toBe(true)
    expect(result.current.keymap.size).toBe(4)
  })
})
