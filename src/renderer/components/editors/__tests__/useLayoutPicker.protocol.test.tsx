// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

// The picker assigns keycode numbers of another keyboard to the connected
// one, so they must become the numbers of the same keys in its protocol.

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { render, fireEvent, screen, waitFor } from '@testing-library/react'
import { useLayoutPicker } from '../useLayoutPicker'
import { getProtocol, recreateKeycodes, setProtocol } from '../../../../shared/keycodes/keycodes'
import type { DeviceInfo } from '../../../../shared/types/protocol'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}))

const CONNECTED: DeviceInfo = {
  vendorId: 1, productId: 2, serialNumber: 'a', productName: 'Test KB', type: 'vial', path: '/dev/hidraw0',
}
const OTHER: DeviceInfo = { vendorId: 3, productId: 4, serialNumber: 'b', productName: 'Probed KB', type: 'vial' }
const definition = { name: 'Other', matrix: { rows: 1, cols: 1 }, layouts: { keymap: [['0,0']] } }
/** KC_MS_U in Vial protocol 5. */
const keymap = { '0,0,0': 0xf0 }

/** A second keyboard of the connected one's model. */
const TWIN: DeviceInfo = { ...CONNECTED, productName: 'Twin KB', path: '/dev/hidraw1' }

const onSelect = vi.fn()
const loadLayout = vi.fn()
const probeDevice = vi.fn()

function Host() {
  const { layoutPickerContent } = useLayoutPicker({
    layout: { keys: [] },
    layers: 1,
    keymap: new Map(),
    effectiveLayoutOptions: new Map(),
    advancableKeys: [],
    scale: 1,
    devices: [CONNECTED, OTHER, TWIN],
    connectedDevice: CONNECTED,
    selectedKey: { row: 0, col: 0 },
    selectedEncoder: null,
    handleKeycodeSelect: onSelect,
    pickerSelectedIndices: new Set(),
    clearPickerSelection: vi.fn(),
    buildKeycodesForLayer: () => ({ keycodes: new Map(), remapped: new Set() }),
    buildEncoderKeycodesForLayer: () => new Map(),
  })
  return <>{layoutPickerContent}</>
}

async function clickKey(container: HTMLElement): Promise<void> {
  await waitFor(() => expect(container.querySelector('[data-key-pos="0,0"]')).not.toBeNull())
  fireEvent.click(container.querySelector('[data-key-pos="0,0"]')!)
}

describe('useLayoutPicker with a keyboard of another Vial protocol', () => {
  const previous = getProtocol()

  beforeEach(() => {
    vi.clearAllMocks()
    setProtocol(6)
    recreateKeycodes()
    Object.defineProperty(window, 'vialAPI', {
      value: {
        loadLayout,
        probeDevice,
        listStoredKeyboards: vi.fn().mockResolvedValue([]),
        pipetteSettingsGet: vi.fn().mockResolvedValue(null),
      },
      writable: true,
      configurable: true,
    })
  })

  afterEach(() => {
    setProtocol(previous)
    recreateKeycodes()
  })

  it('assigns the same key from a file', async () => {
    loadLayout.mockResolvedValue({
      success: true,
      data: JSON.stringify({
        version: 2, uid: 'other', vialProtocol: 5, keymap, encoderLayout: {}, macros: [], layoutOptions: 0,
        tapDance: [], combo: [], keyOverride: [], altRepeatKey: [], qmkSettings: {}, definition,
      }),
    })
    const { container } = render(<Host />)
    fireEvent.click(screen.getByText('editor.keymap.pickerSourceFile'))
    fireEvent.click(await screen.findByText('editor.keymap.pickerLoadFile'))
    await clickKey(container)
    expect(onSelect).toHaveBeenCalledWith(expect.objectContaining({ qmkId: 'KC_MS_U' }))
  })

  it('assigns the same key from a probed keyboard', async () => {
    probeDevice.mockResolvedValue({
      uid: 'other', name: 'Probed KB', vialProtocol: 5, definition, layers: 1, rows: 1, cols: 1,
      keymap, encoderLayout: {}, encoderCount: 0, layoutOptions: 0,
    })
    const { container } = render(<Host />)
    fireEvent.click(await screen.findByText('Probed KB'))
    await clickKey(container)
    expect(onSelect).toHaveBeenCalledWith(expect.objectContaining({ qmkId: 'KC_MS_U' }))
  })

  it('probes the other keyboard of the connected model at its own path', async () => {
    probeDevice.mockResolvedValue({
      uid: 'other', name: 'Twin KB', vialProtocol: 6, definition, layers: 1, rows: 1, cols: 1,
      keymap, encoderLayout: {}, encoderCount: 0, layoutOptions: 0,
    })
    render(<Host />)
    fireEvent.click(await screen.findByText('Twin KB'))

    await waitFor(() => expect(probeDevice).toHaveBeenCalledWith(1, 2, 'a', '/dev/hidraw1'))
  })
})
