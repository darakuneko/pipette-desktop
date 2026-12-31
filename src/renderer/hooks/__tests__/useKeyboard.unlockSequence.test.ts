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

const fake = vi.hoisted(() => ({
  firmware: null as unknown as { exchange(report: Uint8Array): Uint8Array },
  /** Holds back the answers to unlock status reads until it settles. */
  statusGate: null as Promise<void> | null,
  heldReads: 0,
}))

vi.mock('../../../tauri-shim/hid-transport', () => ({
  sendReceive: async (report: Uint8Array) => {
    if (fake.statusGate && report[0] === 0xfe && report[1] === 0x05) {
      fake.heldReads++
      await fake.statusGate
    }
    return fake.firmware.exchange(report)
  },
  send: async (report: Uint8Array) => { fake.firmware.exchange(report) },
}))

const originalVialAPI = window.vialAPI
let firmware: FakeFirmware

beforeEach(() => {
  firmware = new FakeFirmware()
  fake.firmware = firmware
  fake.statusGate = null
  fake.heldReads = 0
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
    expect(prompts).toHaveBeenCalled()
    expect(outcome.result?.ok).toBe(true)
    expect(result.current.loading).toBe(false)
    expect(result.current.unlockStatus.unlocked).toBe(true)
  })

  // Whatever closes the dialog, the connect goes on, asks again or fails.
  it('goes on when a status read after the dialog still says locked', async () => {
    firmware.inProgress = true
    const { result, outcome } = await startReload()

    await act(async () => {
      await finishSequence(async () => {
        firmware.unlocked = false
        await result.current.refreshUnlockStatus()
      })
    })
    await settle()

    expect(outcome.result?.ok).toBe(true)
    expect(result.current.keymap.size).toBe(4)
    expect(result.current.unlockStatus.unlocked).toBe(false)
  })

  it('asks for the dialog again while the sequence is not over', async () => {
    firmware.inProgress = true
    const { prompts, outcome } = await startReload()
    const asked = prompts.mock.calls.length

    await settle()

    expect(prompts.mock.calls.length).toBeGreaterThan(asked)
    expect(outcome.result).toBeNull()
    firmware.gone = true
    await settle()
  })

  it('fails the reload when the keyboard is gone', async () => {
    firmware.inProgress = true
    const { result, outcome } = await startReload()

    firmware.gone = true
    await settle()

    expect(outcome.result).toEqual({ ok: false, reason: 'loadFailed' })
    expect(result.current.loading).toBe(false)
  })

  it('gives up, without a failure to report, when the keyboard is reset', async () => {
    firmware.inProgress = true
    const { result, outcome, prompts } = await startReload()

    act(() => { result.current.reset() })
    await settle()

    expect(outcome.result).toEqual({ ok: false, reason: 'cancelled' })
    const asked = prompts.mock.calls.length
    await settle()
    expect(prompts.mock.calls.length).toBe(asked)
    expect(result.current.keymap.size).toBe(0)
  })

  it.each([
    { name: 'answers', fails: false },
    { name: 'fails', fails: true },
  ])('gives up when the keyboard is reset while a status read that then $name is under way', async ({ fails }) => {
    firmware.inProgress = true
    const { result, outcome, prompts } = await startReload()
    let release!: () => void
    fake.statusGate = new Promise<void>((resolve) => { release = resolve })
    await vi.waitFor(() => expect(fake.heldReads).toBe(1), { timeout: 2_000 })
    const asked = prompts.mock.calls.length

    act(() => { result.current.reset() })
    firmware.gone = fails
    fake.statusGate = null
    release()
    await settle()

    expect(outcome.result).toEqual({ ok: false, reason: 'cancelled' })
    expect(prompts.mock.calls.length).toBe(asked)
  })

  it('shows nothing of a keyboard that was reset while it was read', async () => {
    const { result } = renderHook(() => useKeyboard())
    let outcome: ReloadResult | undefined

    await act(async () => {
      const reloading = result.current.reload()
      result.current.reset()
      outcome = await reloading
    })

    expect(outcome).toEqual({ ok: false, reason: 'cancelled' })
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
