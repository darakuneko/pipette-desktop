// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { describe, it, expect, vi, afterEach, beforeEach } from 'vitest'
import { renderHook } from '@testing-library/react'
import { useSessionRestore, toLastDevice, sameLastDevice } from '../useSessionRestore'
import type { DeviceInfo } from '../../../shared/types/protocol'
import type { LastDeviceInfo } from '../../../shared/types/app-config'

function makeDevice(overrides: Partial<DeviceInfo> = {}): DeviceInfo {
  return {
    vendorId: 0x1234,
    productId: 0x5678,
    productName: 'Test Keyboard',
    serialNumber: 'SN001',
    type: 'vial',
    ...overrides,
  }
}

beforeEach(() => {
  vi.useFakeTimers()
})

afterEach(() => {
  vi.useRealTimers()
  vi.restoreAllMocks()
})

describe('useSessionRestore', () => {
  it('connects on a serial-preferred match when multiple devices share vendorId/productId', () => {
    const stored: LastDeviceInfo = { vendorId: 0x1234, productId: 0x5678, serialNumber: 'SN002' }
    const wrongSerial = makeDevice({ serialNumber: 'SN001' })
    const rightSerial = makeDevice({ serialNumber: 'SN002' })
    const connect = vi.fn()

    renderHook(() => useSessionRestore({
      configLoaded: true,
      restoreEnabled: true,
      devices: [wrongSerial, rightSerial],
      connectedDevice: null,
      connecting: false,
      lastDevice: stored,
      connect,
    }))

    expect(connect).toHaveBeenCalledTimes(1)
    expect(connect).toHaveBeenCalledWith(rightSerial)
  })

  it('falls back to a vendorId/productId match when no serial is stored', () => {
    const stored: LastDeviceInfo = { vendorId: 0x1234, productId: 0x5678 }
    const device = makeDevice({ serialNumber: 'whatever' })
    const connect = vi.fn()

    renderHook(() => useSessionRestore({
      configLoaded: true,
      restoreEnabled: true,
      devices: [device],
      connectedDevice: null,
      connecting: false,
      lastDevice: stored,
      connect,
    }))

    expect(connect).toHaveBeenCalledTimes(1)
    expect(connect).toHaveBeenCalledWith(device)
  })

  it('is one-shot — a second devices-list refresh after a successful match does not connect again', () => {
    const stored: LastDeviceInfo = { vendorId: 0x1234, productId: 0x5678 }
    const device = makeDevice()
    const connect = vi.fn()

    const { rerender } = renderHook(({ devices }) => useSessionRestore({
      configLoaded: true,
      restoreEnabled: true,
      devices,
      connectedDevice: null,
      connecting: false,
      lastDevice: stored,
      connect,
    }), { initialProps: { devices: [device] } })

    expect(connect).toHaveBeenCalledTimes(1)

    // Simulate another poll tick still returning the same device.
    rerender({ devices: [makeDevice()] })

    expect(connect).toHaveBeenCalledTimes(1)
  })

  it('gives up silently 10 seconds after mount without a message or state churn', () => {
    const stored: LastDeviceInfo = { vendorId: 0x1234, productId: 0x5678 }
    const device = makeDevice()
    const connect = vi.fn()

    const { rerender } = renderHook(({ devices }) => useSessionRestore({
      configLoaded: true,
      restoreEnabled: true,
      devices,
      connectedDevice: null,
      connecting: false,
      lastDevice: stored,
      connect,
    }), { initialProps: { devices: [] as DeviceInfo[] } })

    vi.advanceTimersByTime(10_001)
    // A matching device only shows up after the deadline has passed.
    rerender({ devices: [device] })

    expect(connect).not.toHaveBeenCalled()
  })

  it('suppresses the restore attempt once the user connects a device themselves first', () => {
    const stored: LastDeviceInfo = { vendorId: 0x1234, productId: 0x5678 }
    const userDevice = makeDevice({ vendorId: 0x9999, productId: 0x1111 })
    const matchingDevice = makeDevice()
    const connect = vi.fn()

    const { rerender } = renderHook(({ connectedDevice, devices }) => useSessionRestore({
      configLoaded: true,
      restoreEnabled: true,
      devices,
      connectedDevice,
      connecting: false,
      lastDevice: stored,
      connect,
    }), { initialProps: { connectedDevice: userDevice as DeviceInfo | null, devices: [] as DeviceInfo[] } })

    // The matching device only appears in the list after the user already connected.
    rerender({ connectedDevice: userDevice, devices: [matchingDevice] })

    expect(connect).not.toHaveBeenCalled()
  })

  it('does not connect when disabled (restoreLastSession off or lastDevice null)', () => {
    const device = makeDevice()
    const connect = vi.fn()

    renderHook(() => useSessionRestore({
      configLoaded: true,
      restoreEnabled: false,
      devices: [device],
      connectedDevice: null,
      connecting: false,
      lastDevice: { vendorId: 0x1234, productId: 0x5678 },
      connect,
    }))

    expect(connect).not.toHaveBeenCalled()
  })

  it('does not connect when lastDevice is null even if enabled', () => {
    const device = makeDevice()
    const connect = vi.fn()

    renderHook(() => useSessionRestore({
      configLoaded: true,
      restoreEnabled: true,
      devices: [device],
      connectedDevice: null,
      connecting: false,
      lastDevice: null,
      connect,
    }))

    expect(connect).not.toHaveBeenCalled()
  })

  it('never connects when restoreEnabled is flipped true after launch, even within the 10s window', () => {
    const stored: LastDeviceInfo = { vendorId: 0x1234, productId: 0x5678 }
    const device = makeDevice()
    const connect = vi.fn()

    // configLoaded=true, restoreEnabled=false at the moment config first
    // finishes loading — the arming decision latches here.
    const { rerender } = renderHook(({ restoreEnabled }) => useSessionRestore({
      configLoaded: true,
      restoreEnabled,
      devices: [device],
      connectedDevice: null,
      connecting: false,
      lastDevice: stored,
      connect,
    }), { initialProps: { restoreEnabled: false } })

    expect(connect).not.toHaveBeenCalled()

    // The user opens Settings and turns the toggle ON mid-session, well
    // inside the 10s give-up window.
    rerender({ restoreEnabled: true })
    vi.advanceTimersByTime(5_000)

    expect(connect).not.toHaveBeenCalled()
  })

  it('never connects this session when lastDevice is written after launch (null at config load)', () => {
    const stored: LastDeviceInfo = { vendorId: 0x1234, productId: 0x5678 }
    const device = makeDevice()
    const connect = vi.fn()

    // configLoaded=true, lastDevice=null at the moment config first
    // finishes loading — the arming decision latches here with no device.
    const { rerender } = renderHook(({ lastDevice }) => useSessionRestore({
      configLoaded: true,
      restoreEnabled: true,
      devices: [device],
      connectedDevice: null,
      connecting: false,
      lastDevice,
      connect,
    }), { initialProps: { lastDevice: null as LastDeviceInfo | null } })

    expect(connect).not.toHaveBeenCalled()

    // A device connects manually shortly after launch, writing lastDevice
    // for the *next* launch — this session must not react to it.
    rerender({ lastDevice: stored })
    vi.advanceTimersByTime(5_000)

    expect(connect).not.toHaveBeenCalled()
  })

  it('latches the arming decision at the first configLoaded=true render, ignoring the earlier configLoaded=false render', () => {
    const stored: LastDeviceInfo = { vendorId: 0x1234, productId: 0x5678 }
    const device = makeDevice()
    const connect = vi.fn()

    const { rerender } = renderHook(({ configLoaded }) => useSessionRestore({
      configLoaded,
      restoreEnabled: true,
      devices: [device],
      connectedDevice: null,
      connecting: false,
      lastDevice: stored,
      connect,
    }), { initialProps: { configLoaded: false } })

    expect(connect).not.toHaveBeenCalled()

    rerender({ configLoaded: true })

    expect(connect).toHaveBeenCalledTimes(1)
    expect(connect).toHaveBeenCalledWith(device)
  })
})

describe('useSessionRestore with two keyboards of one model', () => {
  const left = makeDevice({ path: '/dev/hidraw0' })
  const right = makeDevice({ path: '/dev/hidraw1' })

  function restore(stored: LastDeviceInfo, devices: DeviceInfo[]) {
    const connect = vi.fn()
    renderHook(() => useSessionRestore({
      configLoaded: true, restoreEnabled: true, devices, connectedDevice: null, connecting: false, lastDevice: stored, connect,
    }))
    return connect
  }

  const remembered: LastDeviceInfo = { vendorId: 0x1234, productId: 0x5678, serialNumber: 'SN001' }

  it('connects the one at the remembered path', () => {
    const connect = restore({ ...remembered, path: right.path }, [left, right])
    expect(connect).toHaveBeenCalledWith(right)
  })

  it.each([
    { name: 'no path is remembered', stored: remembered },
    { name: 'neither is at the remembered path', stored: { ...remembered, path: '/dev/hidraw9' } },
  ])('connects neither when $name', ({ stored }) => {
    expect(restore(stored, [left, right])).not.toHaveBeenCalled()
  })

  // A path changes with the port the keyboard is in.
  it('opens the only one of the model although it is at another path', () => {
    const connect = restore({ ...remembered, path: '/dev/hidraw9' }, [left])
    expect(connect).toHaveBeenCalledWith(left)
  })

  // Linux numbers the paths in the order the keyboards appear; the place says
  // where each is plugged in.
  const here = { ...left, place: 'usb-1/input1' }
  const there = { ...right, place: 'usb-2/input1' }

  it('takes the one at the remembered place, whatever its path', () => {
    const connect = restore({ ...remembered, path: here.path, place: there.place }, [here, there])
    expect(connect).toHaveBeenCalledWith(there)
  })

  it.each([
    { name: 'none is at the remembered place', devices: [here, there], place: 'usb-3/input1' },
    { name: 'both report that place', devices: [here, { ...there, place: here.place }], place: here.place },
  ])('connects neither when $name, although one has the remembered path', ({ devices, place }) => {
    expect(restore({ ...remembered, path: here.path, place }, devices)).not.toHaveBeenCalled()
  })

  it.each([
    { name: 'no place was remembered', stored: { ...remembered, path: there.path }, devices: [here, there] },
    { name: 'the system tells no place', stored: { ...remembered, path: right.path, place: here.place }, devices: [left, right] },
  ])('goes by the path when $name', ({ stored, devices }) => {
    expect(restore(stored, devices)).toHaveBeenCalledWith(devices[1])
  })
})

describe('toLastDevice', () => {
  it('keeps the ids and, when the device has them, the serial number and the path', () => {
    expect(toLastDevice(makeDevice({ path: '/dev/hidraw0' }))).toEqual({
      vendorId: 0x1234, productId: 0x5678, serialNumber: 'SN001', path: '/dev/hidraw0',
    })
    expect(toLastDevice(makeDevice({ serialNumber: '' }))).toEqual({ vendorId: 0x1234, productId: 0x5678 })
  })

  it('keeps the place when the system tells one', () => {
    expect(toLastDevice(makeDevice({ path: '/dev/hidraw0', place: 'usb-1/input1' })).place).toBe('usb-1/input1')
  })
})

describe('sameLastDevice', () => {
  const stored = toLastDevice(makeDevice({ path: '/dev/hidraw0', place: 'usb-1/input1' }))

  it.each(['vendorId', 'productId', 'serialNumber', 'path', 'place'] as const)('tells a changed %s', (key) => {
    expect(sameLastDevice(stored, { ...stored, [key]: undefined as never })).toBe(false)
  })

  it('finds an equal one the same, and nothing remembered different', () => {
    expect(sameLastDevice(stored, { ...stored })).toBe(true)
    expect(sameLastDevice(null, stored)).toBe(false)
  })
})

describe('useSessionRestore while the user is connecting', () => {
  it('leaves the choice to the user, also when their keyboard fails to open', () => {
    const connect = vi.fn()
    const chosen = makeDevice({ productId: 0x9999 })
    const remembered = makeDevice()
    const lastDevice: LastDeviceInfo = { vendorId: 0x1234, productId: 0x5678, serialNumber: 'SN001' }
    const { rerender } = renderHook(
      ({ devices, connecting }) => useSessionRestore({
        configLoaded: true, restoreEnabled: true, devices, connectedDevice: null, connecting, lastDevice, connect,
      }),
      { initialProps: { devices: [chosen], connecting: false } },
    )

    // The open of the chosen one is under way when the remembered one appears.
    rerender({ devices: [chosen], connecting: true })
    rerender({ devices: [chosen, remembered], connecting: true })
    expect(connect).not.toHaveBeenCalled()

    rerender({ devices: [chosen, remembered], connecting: false })
    expect(connect).not.toHaveBeenCalled()
  })
})
