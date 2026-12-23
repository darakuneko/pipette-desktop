// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom
//
// A snapshot of Vial protocol 5 exported while the keycodes on screen are
// those of protocol 6 (the firmware was updated since): every export names
// the keys of the snapshot.

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { renderHook } from '@testing-library/react'
import { useSnapshotActions } from '../../components/data-modal/useSnapshotActions'
import { useEntryOperations } from '../../hooks/useEntryOperations'
import { getProtocol, recreateKeycodes, setProtocol } from '../../../shared/keycodes/keycodes'
import type { VilFile } from '../../../shared/types/protocol'

const pdfInputs = vi.hoisted(() => [] as string[][])
vi.mock('../../../shared/pdf-export', () => ({
  generateKeymapPdf: (input: { keymap: Map<string, number>; serializeKeycode: (code: number) => string; macros: { keycodes: number[] }[][] }) => {
    pdfInputs.push([...input.keymap.values(), ...input.macros.flatMap((m) => m.flatMap((a) => a.keycodes))].map(input.serializeKeycode))
    return 'pdf'
  },
}))
vi.mock('../../utils/pdf-thumbnail', () => ({ generatePdfThumbnail: async () => 'thumbnail' }))

const definition = { matrix: { rows: 1, cols: 2 }, layouts: { keymap: [['0,0', '0,1']] } }
/** KC_MS_U and RGB_TOG by their protocol 5 numbers. */
const SNAPSHOT: VilFile = {
  version: 2, uid: '0x1', vialProtocol: 5, viaProtocol: 9, definition,
  keymap: { '0,0,0': 0xf0, '0,0,1': 0x5cc2 }, encoderLayout: {},
  macros: [1, 5, 0xc2, 0x5c, 0], macroJson: [[['tap', 'RGB_TOG']]],
  layoutOptions: 0, tapDance: [], combo: [], keyOverride: [], altRepeatKey: [], qmkSettings: {},
}

const api = {
  snapshotStoreLoad: vi.fn(),
  saveLayout: vi.fn(),
  exportKeymapC: vi.fn(),
  exportPdf: vi.fn(),
  hubUploadPost: vi.fn(),
}

function expectVialGui(json: string): void {
  const file = JSON.parse(json) as Record<string, unknown>
  expect(file).toMatchObject({ vial_protocol: 5, via_protocol: 9, layout: [[['KC_MS_U', 'RGB_TOG']]] })
  expect((file.macro as unknown[])[0]).toEqual([['tap', 'RGB_TOG']])
}

describe('exports of a snapshot of another Vial protocol', () => {
  const previous = getProtocol()

  beforeEach(() => {
    vi.clearAllMocks()
    pdfInputs.length = 0
    setProtocol(6)
    recreateKeycodes()
    api.snapshotStoreLoad.mockResolvedValue({ success: true, data: JSON.stringify(SNAPSHOT) })
    Object.defineProperty(window, 'vialAPI', { value: api, writable: true, configurable: true })
  })

  afterEach(() => {
    expect(getProtocol()).toBe(6)
    setProtocol(previous)
    recreateKeycodes()
  })

  const entryOptions = {
    keyboardUid: '0x1', definition, macroCount: 1, vialProtocol: 6, viaProtocol: 12, qmkSettingsValues: {},
    dynamicCountsFeatureFlags: 0, layoutStoreEntries: [], deviceName: 'KB',
  }

  it('names the keys of the snapshot in the exports of the Data modal', async () => {
    const { result } = renderHook(() => useSnapshotActions({ uid: '0x1', deviceName: 'KB' }))
    await result.current.handleExportVil('s')
    expectVialGui(api.saveLayout.mock.calls[0][0] as string)
    await result.current.handleExportKeymapC('s')
    expect(api.exportKeymapC.mock.calls[0][0]).toMatch(/KC_MS_U.*RGB_TOG|MS_UP.*RGB_TOG/s)
    await result.current.handleExportPdf('s')
    expect(pdfInputs).toEqual([['KC_MS_U', 'RGB_TOG', 'RGB_TOG']])
    await result.current.handleUploadToHub('s', 'Label')
    const post = api.hubUploadPost.mock.calls[0][0] as { vilJson: string; pipetteJson: string; thumbnailBase64: string }
    expectVialGui(post.vilJson)
    expect(JSON.parse(post.pipetteJson)).toEqual(SNAPSHOT)
    expect(post.thumbnailBase64).toBe('thumbnail')
    expect(pdfInputs[1]).toEqual(pdfInputs[0])
  })

  it('names the keys of the snapshot in the exports of a saved layout', async () => {
    const { result } = renderHook(() => useEntryOperations(entryOptions))
    await result.current.handleExportEntryVil('s')
    expectVialGui(api.saveLayout.mock.calls[0][0] as string)
    await result.current.handleExportEntryKeymapC('s')
    expect(api.exportKeymapC.mock.calls[0][0]).toMatch(/KC_MS_U.*RGB_TOG|MS_UP.*RGB_TOG/s)
    await result.current.handleExportEntryPdf('s')
    const post = await result.current.buildHubPostParams({ label: 'Label' }, SNAPSHOT)
    expectVialGui(post.vilJson)
    expect(pdfInputs).toEqual([['KC_MS_U', 'RGB_TOG', 'RGB_TOG'], ['KC_MS_U', 'RGB_TOG', 'RGB_TOG']])
  })

  it('exports a snapshot without a protocol with the one of the keyboard', async () => {
    const { result } = renderHook(() => useEntryOperations(entryOptions))
    const vil = { ...SNAPSHOT, vialProtocol: undefined, viaProtocol: undefined, keymap: { '0,0,0': 0xcd, '0,0,1': 0x7820 }, macros: [], macroJson: undefined }
    const post = await result.current.buildHubPostParams({ label: 'Label' }, vil)
    expect(JSON.parse(post.vilJson)).toMatchObject({ vial_protocol: 6, via_protocol: 12, layout: [[['KC_MS_U', 'RGB_TOG']]] })
  })
})
