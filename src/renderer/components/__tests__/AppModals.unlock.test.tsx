// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom
//
// The unlock dialog as AppModals wires it, against a fake keyboard that
// follows the firmware's rule for an unlock sequence.

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { render, act } from '@testing-library/react'
import type { ComponentProps } from 'react'
import { AppModals } from '../AppModals'
import { FakeFirmware, fakeFirmwareMembers } from '../../hooks/__tests__/fake-vial-firmware'

const fake = vi.hoisted(() => ({ firmware: null as unknown as { exchange(report: Uint8Array): Uint8Array } }))

vi.mock('../../../tauri-shim/hid-transport', () => ({
  sendReceive: async (report: Uint8Array) => fake.firmware.exchange(report),
  send: async (report: Uint8Array) => { fake.firmware.exchange(report) },
}))
vi.mock('react-i18next', async (importOriginal) => ({
  ...(await importOriginal<typeof import('react-i18next')>()),
  useTranslation: () => ({ t: (key: string) => key }),
}))
vi.mock('../../mcp/McpApprovalModal', () => ({ McpApprovalModal: () => null }))
vi.mock('../UpdateAvailableModal', () => ({ StartupUpdateModal: () => null }))
vi.mock('../key-labels/MissingKeyLabelDialog', () => ({ MissingKeyLabelDialog: () => null }))
vi.mock('../i18n-packs/JaRemovedBanner', () => ({ JaRemovedBanner: () => null }))

const KC_D = 0x07
const originalVialAPI = window.vialAPI
let firmware: FakeFirmware

beforeEach(() => {
  vi.useFakeTimers()
  firmware = new FakeFirmware()
  fake.firmware = firmware
  window.vialAPI = fakeFirmwareMembers() as unknown as typeof window.vialAPI
})

afterEach(() => {
  vi.useRealTimers()
  window.vialAPI = originalVialAPI
})

function openDialog() {
  const setShowUnlockDialog = vi.fn()
  const props = {
    device: { isDummy: false, setPollSuspended: vi.fn() },
    keyboard: {
      layout: { keys: [] },
      unlockStatus: { unlocked: false, inProgress: false, keys: [] },
      refreshUnlockStatus: vi.fn(),
      rejectPendingUnlock: vi.fn(),
    },
    editorUI: {
      showUnlockDialog: true,
      setShowUnlockDialog,
      setUnlockMacroWarning: vi.fn(),
      unlockMacroWarning: false,
    },
    startupNotification: { visible: false },
    missingKeyLabel: { missingName: null },
    decodedLayoutOptions: new Map(),
  } as unknown as ComponentProps<typeof AppModals>
  const view = render(<AppModals {...props} />)
  const closeFromOutside = () => view.rerender(
    <AppModals {...props} editorUI={{ ...props.editorUI, showUnlockDialog: false }} />,
  )
  return { setShowUnlockDialog, setPollSuspended: props.device.setPollSuspended, closeFromOutside, view }
}

const advance = (ms: number) => act(async () => { await vi.advanceTimersByTimeAsync(ms) })

describe('AppModals unlock dialog', () => {
  it('starts a sequence on a locked keyboard and closes once it is unlocked', async () => {
    const { setShowUnlockDialog } = openDialog()
    await advance(500)
    expect(firmware.inProgress).toBe(true)
    expect(setShowUnlockDialog).not.toHaveBeenCalled()

    firmware.holdingKeys = true
    await advance(1_000)

    expect(setShowUnlockDialog).toHaveBeenCalledWith(false)
    expect([firmware.unlocked, firmware.inProgress]).toEqual([true, false])
  })

  it('starts none on an unlocked keyboard, so that its later writes are taken', async () => {
    firmware.unlocked = true
    const { setShowUnlockDialog } = openDialog()
    await advance(1_000)
    expect(setShowUnlockDialog).toHaveBeenCalledWith(false)

    await window.vialAPI.setKeycode(0, 0, 0, KC_D)

    expect(firmware.keycode(0, 0)).toBe(KC_D)
    expect(firmware.inProgress).toBe(false)
  })

  // A disconnect resets the UI or takes this view away without either of the
  // dialog's own ways out; the device polls must start again then too.
  it.each(['closed from outside', 'taken away with the view'] as const)(
    'releases the device polls when the dialog is %s',
    async (how) => {
      const { setPollSuspended, closeFromOutside, view } = openDialog()
      await advance(500)
      expect(setPollSuspended).toHaveBeenLastCalledWith(true)

      if (how === 'closed from outside') closeFromOutside()
      else view.unmount()

      expect(setPollSuspended).toHaveBeenLastCalledWith(false)
    },
  )
})
