// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom
// Runs against both vialAPI implementations: a plain mock, and the
// Tauri shim's file members over a mocked Tauri IPC whose commands answer
// what the same mocks return.

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { renderHook, act } from '@testing-library/react'
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { useFileIO, type UseFileIOOptions } from '../useFileIO'
import type { ApplyVilResult } from '../keyboard-types'
import { isVilFile } from '../../../shared/vil-file'
import { filesApi } from '../../../tauri-shim/api/files'
import {
  VALID_VIL,
  VALID_VIL_JSON,
  MISMATCHED_UID_VIL_JSON,
  MODIFIED_VIL,
} from './fixtures/valid-vil'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, values?: { macros?: string }) => (values?.macros ? `${key} ${values.macros}` : key),
  }),
}))

const mockSaveLayout = vi.fn()
const mockLoadLayout = vi.fn()
const mockExportKeymapC = vi.fn()
const mockExportPdf = vi.fn()

function installVialAPI(value: object): void {
  Object.defineProperty(window, 'vialAPI', { value, writable: true, configurable: true })
}

/** The call's arguments as the member received them: without the trailing
 *  ones the caller left out. */
function memberArgs(...args: unknown[]): unknown[] {
  while (args.length > 0 && args[args.length - 1] === undefined) args.pop()
  return args
}

const BACKENDS = [
  {
    name: 'plain mock',
    install: () => {
      installVialAPI({
        saveLayout: mockSaveLayout,
        loadLayout: mockLoadLayout,
        exportKeymapC: mockExportKeymapC,
        exportPdf: mockExportPdf,
      })
    },
  },
  {
    name: 'Tauri shim over mockIPC',
    install: () => {
      mockIPC((cmd, payload) => {
        const args = payload as Record<string, unknown>
        switch (cmd) {
          case 'file_save_layout':
            return mockSaveLayout(...memberArgs(args.json, args.deviceName))
          case 'file_load_layout':
            return mockLoadLayout(...memberArgs(args.title, args.extensions))
          case 'file_export_keymap_c':
            return mockExportKeymapC(...memberArgs(args.content, args.deviceName))
          case 'file_export_pdf':
            return mockExportPdf(...memberArgs(args.base64Data, args.deviceName))
          default:
            throw new Error(`unexpected command ${cmd}`)
        }
      })
      installVialAPI({ ...filesApi })
    },
  },
]

afterEach(() => {
  vi.restoreAllMocks()
  clearMocks()
})

function createHookOptions(overrides?: Partial<UseFileIOOptions>) {
  return {
    deviceUid: VALID_VIL.uid,
    deviceName: 'Test Keyboard',
    serialize: vi.fn(() => VALID_VIL),
    applyVilFile: vi.fn(async (): Promise<ApplyVilResult> => ({ ok: true })),
    ...overrides,
  }
}

describe.each(BACKENDS)('useFileIO ($name)', (backend) => {
  beforeEach(() => {
    vi.clearAllMocks()
    backend.install()
  })

  // ---------------------------------------------------------------------------
  // Keycode range of a loaded file
  // ---------------------------------------------------------------------------

  describe('useFileIO – loadLayout keycode range', () => {
    async function load(data: unknown) {
      mockLoadLayout.mockResolvedValueOnce({ success: true, data: JSON.stringify(data) })
      const opts = createHookOptions()
      const { result } = renderHook(() => useFileIO(opts))
      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.loadLayout()
      })
      return { ok, opts, error: result.current.error }
    }

    const vialGui = (override: Record<string, unknown>) => ({
      version: 1,
      uid: 0,
      vial_protocol: 6,
      layout: [[['KC_A']]],
      ...override,
    })

    beforeEach(() => {
      vi.spyOn(window, 'confirm').mockReturnValue(true)
    })

    it.each([
      ['a native file with an out-of-range keycode', { ...VALID_VIL, keymap: { '0,0,0': 0x10000 } }],
      ['a native file with a negative combo output', { ...VALID_VIL, combo: [{ ...VALID_VIL.combo[0], output: -1 }] }],
      ['a vial-gui file with an out-of-range keycode', vialGui({ layout: [[['0x12345']]] })],
      ['a vial-gui file with an out-of-range encoder', vialGui({ encoder_layout: [[['KC_A', 0x10000]]] })],
      ['a vial-gui file with a macro keycode the macro cannot hold', vialGui({ macro: [[['tap', '0xff05']]] })],
      ['a vial-gui v1 file with a two-byte macro keycode', vialGui({ vial_protocol: 1, macro: [[['tap', '0x7e45']]] })],
    ])('refuses %s without writing', async (_name, data) => {
      const { ok, opts, error } = await load(data)
      expect(ok).toBe(false)
      expect(error).toBe('error.loadFailed')
      expect(opts.applyVilFile).not.toHaveBeenCalled()
      expect(window.confirm).not.toHaveBeenCalled()
    })

    it('loads values with no keycode name', async () => {
      const native = await load({ ...VALID_VIL, keymap: { '0,0,0': 0x7e45 } })
      expect(native.ok).toBe(true)
      const fromVialGui = await load(vialGui({ layout: [[['0x7e45']]], macro: [[['tap', '0x7e45']]] }))
      expect(fromVialGui.ok).toBe(true)
      expect(fromVialGui.opts.applyVilFile).toHaveBeenCalledWith(
        expect.objectContaining({ keymap: { '0,0,0': 0x7e45 } }),
      )
    })

    it('loads a vial-gui file with the protocol its macro bytes are in', async () => {
      const { opts } = await load(vialGui({ vial_protocol: 1, macro: [[['tap', 'KC_A', 'KC_B']]] }))
      expect(opts.applyVilFile).toHaveBeenCalledWith(
        expect.objectContaining({ vialProtocol: 1, macros: [1, 4, 1, 5, 0] }),
      )
    })

    it('makes a file of the keyboard on screen from the names of a vial-gui file', async () => {
      mockLoadLayout.mockResolvedValueOnce({ success: true, data: JSON.stringify(vialGui({ vial_protocol: 1, macro: [[['tap', 'KC_A']]] })) })
      const opts = createHookOptions({ vialProtocol: 6 })
      const { result } = renderHook(() => useFileIO(opts))
      await act(async () => { await result.current.loadLayout() })
      expect(opts.applyVilFile).toHaveBeenCalledWith(
        expect.objectContaining({ vialProtocol: 6, keymap: { '0,0,0': 0x04 }, macros: [1, 1, 4, 0] }),
      )
    })

    it.each([
      ['an operation Pipette does not know', [['text', 'a'], ['hold', 'KC_A']]],
      ['a keycode name Pipette does not know', [['tap', 'KC_A', 'KC_NOPE']]],
      ['an unknown keycode name inside a mask', [['tap', 'LSFT(KC_NOPE)']]],
    ])('refuses a vial-gui file with a macro that has %s', async (_name, macro) => {
      const { opts, error } = await load(vialGui({ macro: [macro] }))
      expect(error).toBe('error.loadFailed')
      expect(opts.applyVilFile).not.toHaveBeenCalled()
    })

    describe('macro text that a macro cannot type', () => {
      const file = vialGui({ macro: [[['text', 'ok']], [['tap', 'KC_A'], ['text', 'é'], ['text', 'x\ty'], ['tap', 'KC_B']]] })

      it('names the macros before anything is written, then loads the rest of them', async () => {
        const { ok, opts } = await load(file)
        expect(window.confirm).toHaveBeenCalledWith('fileIO.macroTextConfirm M1')
        expect(ok).toBe(true)
        expect(opts.applyVilFile).toHaveBeenCalledWith(expect.objectContaining({
          macros: [0x6f, 0x6b, 0, 1, 1, 4, 0x78, 0x79, 1, 1, 5, 0],
          macroJson: [[['text', 'ok']], [['tap', 'KC_A'], ['text', 'xy'], ['tap', 'KC_B']]],
        }))
      })

      it('loads nothing when the user cancels', async () => {
        vi.mocked(window.confirm).mockImplementation((message) => !message?.startsWith('fileIO.macroTextConfirm'))
        const { ok, opts, error } = await load(file)
        expect(ok).toBe(false)
        expect(error).toBeNull()
        expect(opts.applyVilFile).not.toHaveBeenCalled()
      })
    })

    it('reads hex keycodes with the protocol of the file, as it does names', async () => {
      // LCSG(KC_A) has one number in both protocols, LCSG_T(KC_A) another in each.
      const data = vialGui({
        vial_protocol: 6,
        layout: [[['0x2b04', '0xb04', -1]]],
        encoder_layout: [[['0x2b04', 'KC_A']]],
        macro: [[['tap', '0x2b04'], ['text', '0x2b04']]],
        tap_dance: [['0x2b04', 'KC_NO', 'KC_NO', 'KC_NO', 200]],
        combo: [['KC_A', 'KC_B', 'KC_NO', 'KC_NO', '0x2b04']],
        key_override: [{ trigger: '0x2b04', replacement: '0x2b04' }],
        alt_repeat_key: [{ keycode: '0x2b04', alt_keycode: '0x2b04' }],
      })
      mockLoadLayout.mockResolvedValueOnce({ success: true, data: JSON.stringify(data) })
      const opts = createHookOptions({ vialProtocol: 5 })
      const { result } = renderHook(() => useFileIO(opts))
      await act(async () => { await result.current.loadLayout() })
      expect(opts.applyVilFile).toHaveBeenCalledWith(expect.objectContaining({
        keymap: { '0,0,0': 0x6b04, '0,0,1': 0xb04 },
        encoderLayout: { '0,0,0': 0x6b04, '0,0,1': 4 },
        macros: [1, 5, 4, 0x6b, ...new TextEncoder().encode('0x2b04'), 0],
        tapDance: [expect.objectContaining({ onTap: 0x6b04, tappingTerm: 200 })],
        combo: [expect.objectContaining({ output: 0x6b04 })],
        keyOverride: [expect.objectContaining({ triggerKey: 0x6b04, replacementKey: 0x6b04 })],
        altRepeatKey: [expect.objectContaining({ lastKey: 0x6b04, altKey: 0x6b04 })],
      }))
    })

    it('loads a vial-gui file with -1 for a missing encoder', async () => {
      const { ok, opts } = await load(vialGui({ encoder_layout: [[[-1, -1], ['KC_A', 'KC_B']]] }))
      expect(ok).toBe(true)
      expect(opts.applyVilFile).toHaveBeenCalledWith(
        expect.objectContaining({ encoderLayout: { '0,1,0': 0x04, '0,1,1': 0x05 } }),
      )
    })
  })

  // ---------------------------------------------------------------------------
  // Save Layout
  // ---------------------------------------------------------------------------

  describe('useFileIO – saveLayout', () => {
    it('serializes and sends JSON via vialAPI on save (native format without serializeVialGui)', async () => {
      mockSaveLayout.mockResolvedValueOnce({ success: true, filePath: '/tmp/keyboard.vil' })
      const opts = createHookOptions()
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.saveLayout()
      })

      expect(ok).toBe(true)
      expect(opts.serialize).toHaveBeenCalledOnce()
      expect(mockSaveLayout).toHaveBeenCalledWith(
        JSON.stringify(VALID_VIL, null, 2),
        'Test Keyboard',
      )
    })

    it('uses serializeVialGui when provided', async () => {
      mockSaveLayout.mockResolvedValueOnce({ success: true, filePath: '/tmp/keyboard.vil' })
      const vialGuiJson = '{"version":1,"layout":[]}'
      const opts = createHookOptions({
        serializeVialGui: vi.fn(() => vialGuiJson),
      })
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.saveLayout()
      })

      expect(ok).toBe(true)
      expect(opts.serializeVialGui).toHaveBeenCalledOnce()
      expect(opts.serialize).not.toHaveBeenCalled()
      expect(mockSaveLayout).toHaveBeenCalledWith(vialGuiJson, 'Test Keyboard')
    })

    it('returns false and shows no error when user cancels dialog', async () => {
      mockSaveLayout.mockResolvedValueOnce({ success: false, error: 'cancelled' })
      const opts = createHookOptions()
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.saveLayout()
      })

      expect(ok).toBe(false)
      expect(result.current.error).toBeNull()
    })

    it('returns false and sets error on IPC failure', async () => {
      mockSaveLayout.mockResolvedValueOnce({ success: false, error: 'write error' })
      const opts = createHookOptions()
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.saveLayout()
      })

      expect(ok).toBe(false)
      expect(result.current.error).toBe('error.saveFailed')
    })

    it('sets error on IPC exception', async () => {
      mockSaveLayout.mockRejectedValueOnce(new Error('IPC crash'))
      const opts = createHookOptions()
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.saveLayout()
      })

      expect(ok).toBe(false)
      expect(result.current.error).toBe('error.saveFailed')
    })

    it('sets error when serialize throws', async () => {
      const opts = createHookOptions({
        serialize: vi.fn(() => {
          throw new Error('serialization failure')
        }),
      })
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.saveLayout()
      })

      expect(ok).toBe(false)
      expect(result.current.error).toBe('error.saveFailed')
      expect(mockSaveLayout).not.toHaveBeenCalled()
    })

    it('manages saving flag during operation', async () => {
      let resolveIpc!: (v: unknown) => void
      mockSaveLayout.mockReturnValueOnce(
        new Promise((r) => {
          resolveIpc = r
        }),
      )
      const opts = createHookOptions()
      const { result } = renderHook(() => useFileIO(opts))

      expect(result.current.saving).toBe(false)

      let promise: Promise<boolean>
      act(() => {
        promise = result.current.saveLayout()
      })
      expect(result.current.saving).toBe(true)

      await act(async () => {
        resolveIpc({ success: true })
        await promise!
      })
      expect(result.current.saving).toBe(false)
    })

    it('clears previous error on new save', async () => {
      // First call fails
      mockSaveLayout.mockResolvedValueOnce({ success: false, error: 'write error' })
      const opts = createHookOptions()
      const { result } = renderHook(() => useFileIO(opts))

      await act(async () => {
        await result.current.saveLayout()
      })
      expect(result.current.error).toBe('error.saveFailed')

      // Second call succeeds — error should clear
      mockSaveLayout.mockResolvedValueOnce({ success: true })
      await act(async () => {
        await result.current.saveLayout()
      })
      expect(result.current.error).toBeNull()
    })
  })

  // ---------------------------------------------------------------------------
  // Load Layout
  // ---------------------------------------------------------------------------

  describe('useFileIO – loadLayout', () => {
    it('loads valid VilFile and calls applyVilFile', async () => {
      mockLoadLayout.mockResolvedValueOnce({
        success: true,
        data: VALID_VIL_JSON,
        filePath: '/tmp/keyboard.vil',
      })
      const opts = createHookOptions()
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.loadLayout()
      })

      expect(ok).toBe(true)
      expect(opts.applyVilFile).toHaveBeenCalledOnce()
      expect(opts.applyVilFile).toHaveBeenCalledWith(VALID_VIL)
    })

    it('returns false and shows no error when user cancels dialog', async () => {
      mockLoadLayout.mockResolvedValueOnce({ success: false, error: 'cancelled' })
      const opts = createHookOptions()
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.loadLayout()
      })

      expect(ok).toBe(false)
      expect(result.current.error).toBeNull()
      expect(opts.applyVilFile).not.toHaveBeenCalled()
    })

    it('returns false and sets error on IPC failure', async () => {
      mockLoadLayout.mockResolvedValueOnce({ success: false, error: 'read error' })
      const opts = createHookOptions()
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.loadLayout()
      })

      expect(ok).toBe(false)
      expect(result.current.error).toBe('error.loadFailed')
    })

    it('sets error on IPC exception', async () => {
      mockLoadLayout.mockRejectedValueOnce(new Error('IPC crash'))
      const opts = createHookOptions()
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.loadLayout()
      })

      expect(ok).toBe(false)
      expect(result.current.error).toBe('error.loadFailed')
    })

    it('sets error when applyVilFile rejects', async () => {
      mockLoadLayout.mockResolvedValueOnce({
        success: true,
        data: VALID_VIL_JSON,
      })
      const opts = createHookOptions({
        applyVilFile: vi.fn(async () => {
          throw new Error('device communication failure')
        }),
      })
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.loadLayout()
      })

      expect(ok).toBe(false)
      expect(result.current.error).toBe('error.loadFailed')
    })

    // applyVilFile resolving { ok: false, ... } is a distinct outcome from it
    // throwing (the parse/format-error catch above) — the message must say
    // whether the device was restored.
    it('sets error.applyRolledBack when applyVilFile resolves rolledBack: true', async () => {
      mockLoadLayout.mockResolvedValueOnce({ success: true, data: VALID_VIL_JSON })
      const opts = createHookOptions({
        applyVilFile: vi.fn(async (): Promise<ApplyVilResult> => ({ ok: false, rolledBack: true })),
      })
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.loadLayout()
      })

      expect(ok).toBe(false)
      expect(result.current.error).toBe('error.applyRolledBack')
    })

    it('says that the macros do not fit when applyVilFile refuses the file', async () => {
      mockLoadLayout.mockResolvedValueOnce({ success: true, data: VALID_VIL_JSON })
      const opts = createHookOptions({
        applyVilFile: vi.fn(async (): Promise<ApplyVilResult> => ({ ok: false, reason: 'macrosTooLarge' })),
      })
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.loadLayout()
      })

      expect(ok).toBe(false)
      expect(result.current.error).toBe('error.macrosTooLarge')
    })

    it('sets error.applyNotRolledBack when applyVilFile resolves rolledBack: false', async () => {
      mockLoadLayout.mockResolvedValueOnce({ success: true, data: VALID_VIL_JSON })
      const opts = createHookOptions({
        applyVilFile: vi.fn(async (): Promise<ApplyVilResult> => ({ ok: false, rolledBack: false })),
      })
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.loadLayout()
      })

      expect(ok).toBe(false)
      expect(result.current.error).toBe('error.applyNotRolledBack')
    })

    it('sets error when IPC returns success but data is undefined', async () => {
      mockLoadLayout.mockResolvedValueOnce({
        success: true,
        data: undefined,
      })
      const opts = createHookOptions()
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.loadLayout()
      })

      expect(ok).toBe(false)
      expect(result.current.error).toBe('error.loadFailed')
      expect(opts.applyVilFile).not.toHaveBeenCalled()
    })

    it('sets error on invalid JSON data', async () => {
      mockLoadLayout.mockResolvedValueOnce({
        success: true,
        data: 'this is not json {{{',
        filePath: '/tmp/bad.vil',
      })
      const opts = createHookOptions()
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.loadLayout()
      })

      expect(ok).toBe(false)
      expect(result.current.error).toBe('error.loadFailed')
      expect(opts.applyVilFile).not.toHaveBeenCalled()
    })

    it('sets error when JSON does not match VilFile schema', async () => {
      mockLoadLayout.mockResolvedValueOnce({
        success: true,
        data: JSON.stringify({ foo: 'bar', baz: 42 }),
        filePath: '/tmp/random.vil',
      })
      const opts = createHookOptions()
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.loadLayout()
      })

      expect(ok).toBe(false)
      expect(result.current.error).toBe('error.loadFailed')
      expect(opts.applyVilFile).not.toHaveBeenCalled()
    })

    it('loads vial-gui format .vil files and converts to Pipette format', async () => {
      const vialGuiVil = readFileSync(
        join(__dirname, 'fixtures', 'bento-max.vil'),
        'utf-8',
      )

      // Verify it's valid JSON and recognized as vial-gui format
      const parsed = JSON.parse(vialGuiVil)
      expect(parsed).toBeDefined()
      expect(isVilFile(parsed)).toBe(false)

      mockLoadLayout.mockResolvedValueOnce({
        success: true,
        data: vialGuiVil,
        filePath: '/tmp/bento max.vil',
      })
      // Use matching UID so no confirm dialog needed
      const vialGuiUid = '0xFBD8239B8804FAEA'
      const opts = createHookOptions({ deviceUid: vialGuiUid })
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.loadLayout()
      })

      expect(ok).toBe(true)
      expect(opts.applyVilFile).toHaveBeenCalledOnce()
      const applied = vi.mocked(opts.applyVilFile).mock.calls[0][0]
      // Should have converted to Pipette VilFile format
      expect(applied.uid).toBe(vialGuiUid)
      expect(typeof applied.keymap).toBe('object')
      expect(applied.keymap['0,0,0']).toBeDefined()
      expect(applied.layoutOptions).toBe(0)
      expect(Array.isArray(applied.tapDance)).toBe(true)
      expect(Array.isArray(applied.combo)).toBe(true)
      expect(Array.isArray(applied.keyOverride)).toBe(true)
      expect(Array.isArray(applied.altRepeatKey)).toBe(true)
      // macroJson should be preserved from the vial-gui source
      expect(applied.macroJson).toEqual(parsed.macro)
    })

    it('rejects empty JSON object', async () => {
      mockLoadLayout.mockResolvedValueOnce({
        success: true,
        data: '{}',
        filePath: '/tmp/empty.vil',
      })
      const opts = createHookOptions()
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.loadLayout()
      })

      expect(ok).toBe(false)
      expect(result.current.error).toBe('error.loadFailed')
    })

    it('rejects JSON array', async () => {
      mockLoadLayout.mockResolvedValueOnce({
        success: true,
        data: '[1, 2, 3]',
        filePath: '/tmp/array.vil',
      })
      const opts = createHookOptions()
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.loadLayout()
      })

      expect(ok).toBe(false)
      expect(result.current.error).toBe('error.loadFailed')
    })

    it('rejects binary/non-text content', async () => {
      mockLoadLayout.mockResolvedValueOnce({
        success: true,
        data: '\x00\x01\x02\x03\xff',
        filePath: '/tmp/binary.bin',
      })
      const opts = createHookOptions()
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.loadLayout()
      })

      expect(ok).toBe(false)
      expect(result.current.error).toBe('error.loadFailed')
    })

    it('manages loading flag during operation', async () => {
      let resolveIpc!: (v: unknown) => void
      mockLoadLayout.mockReturnValueOnce(
        new Promise((r) => {
          resolveIpc = r
        }),
      )
      const opts = createHookOptions()
      const { result } = renderHook(() => useFileIO(opts))

      expect(result.current.loading).toBe(false)

      let promise: Promise<boolean>
      act(() => {
        promise = result.current.loadLayout()
      })
      expect(result.current.loading).toBe(true)

      await act(async () => {
        resolveIpc({ success: true, data: VALID_VIL_JSON })
        await promise!
      })
      expect(result.current.loading).toBe(false)
    })

    it('clears previous error on new load', async () => {
      // First call fails
      mockLoadLayout.mockResolvedValueOnce({ success: false, error: 'read error' })
      const opts = createHookOptions()
      const { result } = renderHook(() => useFileIO(opts))

      await act(async () => {
        await result.current.loadLayout()
      })
      expect(result.current.error).toBe('error.loadFailed')

      // Second call succeeds — error should clear
      mockLoadLayout.mockResolvedValueOnce({
        success: true,
        data: VALID_VIL_JSON,
      })
      await act(async () => {
        await result.current.loadLayout()
      })
      expect(result.current.error).toBeNull()
    })
  })

  // ---------------------------------------------------------------------------
  // UID mismatch
  // ---------------------------------------------------------------------------

  describe('useFileIO – UID mismatch', () => {
    it('loads without confirmation when UIDs match', async () => {
      mockLoadLayout.mockResolvedValueOnce({
        success: true,
        data: VALID_VIL_JSON,
      })
      const confirmSpy = vi.spyOn(window, 'confirm')
      const opts = createHookOptions({ deviceUid: VALID_VIL.uid })
      const { result } = renderHook(() => useFileIO(opts))

      await act(async () => {
        await result.current.loadLayout()
      })

      expect(confirmSpy).not.toHaveBeenCalled()
      expect(opts.applyVilFile).toHaveBeenCalledOnce()
    })

    it('loads without confirmation when device UID is 0x0 (example UID)', async () => {
      mockLoadLayout.mockResolvedValueOnce({
        success: true,
        data: MISMATCHED_UID_VIL_JSON,
      })
      const confirmSpy = vi.spyOn(window, 'confirm')
      const opts = createHookOptions({ deviceUid: '0x0' })
      const { result } = renderHook(() => useFileIO(opts))

      await act(async () => {
        await result.current.loadLayout()
      })

      expect(confirmSpy).not.toHaveBeenCalled()
      expect(opts.applyVilFile).toHaveBeenCalledOnce()
    })

    it('shows confirmation when UIDs differ', async () => {
      mockLoadLayout.mockResolvedValueOnce({
        success: true,
        data: MISMATCHED_UID_VIL_JSON,
      })
      const confirmSpy = vi.spyOn(window, 'confirm').mockReturnValue(true)
      const opts = createHookOptions({ deviceUid: VALID_VIL.uid })
      const { result } = renderHook(() => useFileIO(opts))

      await act(async () => {
        await result.current.loadLayout()
      })

      expect(confirmSpy).toHaveBeenCalledWith('fileIO.uidMismatchConfirm')
      expect(opts.applyVilFile).toHaveBeenCalledOnce()
    })

    it('treats uppercase and lowercase UIDs as matching', async () => {
      // Device reports lowercase hex, file has uppercase — should match
      mockLoadLayout.mockResolvedValueOnce({
        success: true,
        data: VALID_VIL_JSON, // uid: '0xFBF3B07838D7076A'
      })
      const confirmSpy = vi.spyOn(window, 'confirm')
      const opts = createHookOptions({ deviceUid: '0xfbf3b07838d7076a' })
      const { result } = renderHook(() => useFileIO(opts))

      await act(async () => {
        await result.current.loadLayout()
      })

      expect(confirmSpy).not.toHaveBeenCalled()
      expect(opts.applyVilFile).toHaveBeenCalledOnce()
    })

    it('aborts load when user rejects UID mismatch confirmation', async () => {
      mockLoadLayout.mockResolvedValueOnce({
        success: true,
        data: MISMATCHED_UID_VIL_JSON,
      })
      vi.spyOn(window, 'confirm').mockReturnValue(false)
      const opts = createHookOptions({ deviceUid: VALID_VIL.uid })
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.loadLayout()
      })

      expect(ok).toBe(false)
      expect(opts.applyVilFile).not.toHaveBeenCalled()
      expect(result.current.error).toBeNull()
    })
  })

  // ---------------------------------------------------------------------------
  // Save → Load roundtrip
  // ---------------------------------------------------------------------------

  describe('useFileIO – roundtrip', () => {
    it('save then load preserves data', async () => {
      const opts = createHookOptions()

      // Save: capture the JSON string sent via vialAPI
      mockSaveLayout.mockResolvedValueOnce({ success: true, filePath: '/tmp/test.vil' })
      const { result } = renderHook(() => useFileIO(opts))

      await act(async () => {
        await result.current.saveLayout()
      })

      const savedJson = mockSaveLayout.mock.calls[0][0] as string

      // Load: feed the saved JSON back
      mockLoadLayout.mockResolvedValueOnce({
        success: true,
        data: savedJson,
      })

      await act(async () => {
        await result.current.loadLayout()
      })

      expect(opts.applyVilFile).toHaveBeenCalledOnce()
      const applied = vi.mocked(opts.applyVilFile).mock.calls[0][0]
      expect(applied).toEqual(VALID_VIL)
    })

    it('save with modified keycodes then load reflects changes', async () => {
      const opts = createHookOptions({
        serialize: vi.fn(() => MODIFIED_VIL),
      })

      mockSaveLayout.mockResolvedValueOnce({ success: true })
      const { result } = renderHook(() => useFileIO(opts))

      await act(async () => {
        await result.current.saveLayout()
      })

      const savedJson = mockSaveLayout.mock.calls[0][0] as string

      // Load back
      mockLoadLayout.mockResolvedValueOnce({ success: true, data: savedJson })

      await act(async () => {
        await result.current.loadLayout()
      })

      const applied = vi.mocked(opts.applyVilFile).mock.calls[0][0]
      // Verify the changed keycodes are present
      expect(applied.keymap['0,0,0']).toBe(0x04) // KC_A
      expect(applied.keymap['0,0,1']).toBe(0x05) // KC_B
      // Original unchanged keys should remain
      expect(applied.keymap['0,1,5']).toBe(0x1e) // KC_1
    })
  })

  // ---------------------------------------------------------------------------
  // Export keymap.c
  // ---------------------------------------------------------------------------

  describe('useFileIO – exportKeymapC', () => {
    const keymapCContent = '/* generated keymap.c */'

    it('calls vialAPI.exportKeymapC with generated content', async () => {
      mockExportKeymapC.mockResolvedValueOnce({ success: true, filePath: '/tmp/keymap.c' })
      const opts = createHookOptions({ keymapCGenerator: () => keymapCContent })
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.exportKeymapC()
      })

      expect(ok).toBe(true)
      expect(mockExportKeymapC).toHaveBeenCalledWith(keymapCContent, 'Test Keyboard')
    })

    it('returns false and shows no error when user cancels dialog', async () => {
      mockExportKeymapC.mockResolvedValueOnce({ success: false, error: 'cancelled' })
      const opts = createHookOptions({ keymapCGenerator: () => keymapCContent })
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.exportKeymapC()
      })

      expect(ok).toBe(false)
      expect(result.current.error).toBeNull()
    })

    it('returns false and sets error on IPC failure', async () => {
      mockExportKeymapC.mockResolvedValueOnce({ success: false, error: 'write error' })
      const opts = createHookOptions({ keymapCGenerator: () => keymapCContent })
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.exportKeymapC()
      })

      expect(ok).toBe(false)
      expect(result.current.error).toBe('error.exportKeymapCFailed')
    })

    it('sets error on IPC exception', async () => {
      mockExportKeymapC.mockRejectedValueOnce(new Error('IPC crash'))
      const opts = createHookOptions({ keymapCGenerator: () => keymapCContent })
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.exportKeymapC()
      })

      expect(ok).toBe(false)
      expect(result.current.error).toBe('error.exportKeymapCFailed')
    })

    it('returns false when no keymapCGenerator provided', async () => {
      const opts = createHookOptions()
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.exportKeymapC()
      })

      expect(ok).toBe(false)
      expect(mockExportKeymapC).not.toHaveBeenCalled()
    })
  })

  // ---------------------------------------------------------------------------
  // Export PDF
  // ---------------------------------------------------------------------------

  describe('useFileIO – exportPdf', () => {
    const pdfBase64 = 'JVBER...' // mock base64

    it('calls vialAPI.exportPdf with generated base64', async () => {
      mockExportPdf.mockResolvedValueOnce({ success: true, filePath: '/tmp/keymap.pdf' })
      const opts = createHookOptions({ pdfGenerator: () => pdfBase64 })
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.exportPdf()
      })

      expect(ok).toBe(true)
      expect(mockExportPdf).toHaveBeenCalledWith(pdfBase64, 'Test Keyboard')
    })

    it('returns false and shows no error when user cancels dialog', async () => {
      mockExportPdf.mockResolvedValueOnce({ success: false, error: 'cancelled' })
      const opts = createHookOptions({ pdfGenerator: () => pdfBase64 })
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.exportPdf()
      })

      expect(ok).toBe(false)
      expect(result.current.error).toBeNull()
    })

    it('returns false and sets error on IPC failure', async () => {
      mockExportPdf.mockResolvedValueOnce({ success: false, error: 'write error' })
      const opts = createHookOptions({ pdfGenerator: () => pdfBase64 })
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.exportPdf()
      })

      expect(ok).toBe(false)
      expect(result.current.error).toBe('error.exportPdfFailed')
    })

    it('sets error on IPC exception', async () => {
      mockExportPdf.mockRejectedValueOnce(new Error('IPC crash'))
      const opts = createHookOptions({ pdfGenerator: () => pdfBase64 })
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.exportPdf()
      })

      expect(ok).toBe(false)
      expect(result.current.error).toBe('error.exportPdfFailed')
    })

    it('returns false when no pdfGenerator provided', async () => {
      const opts = createHookOptions()
      const { result } = renderHook(() => useFileIO(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.exportPdf()
      })

      expect(ok).toBe(false)
      expect(mockExportPdf).not.toHaveBeenCalled()
    })
  })

  // ---------------------------------------------------------------------------
  // VilFile with missing required fields
  // ---------------------------------------------------------------------------

  describe('useFileIO – partial VilFile rejection', () => {
    const requiredFields = [
      'uid',
      'keymap',
      'encoderLayout',
      'macros',
      'layoutOptions',
      'tapDance',
      'combo',
      'keyOverride',
      'altRepeatKey',
      'qmkSettings',
    ]

    for (const field of requiredFields) {
      it(`rejects VilFile missing "${field}"`, async () => {
        const incomplete = { ...VALID_VIL }
        delete (incomplete as Record<string, unknown>)[field]
        mockLoadLayout.mockResolvedValueOnce({
          success: true,
          data: JSON.stringify(incomplete),
        })
        const opts = createHookOptions()
        const { result } = renderHook(() => useFileIO(opts))

        let ok: boolean | undefined
        await act(async () => {
          ok = await result.current.loadLayout()
        })

        expect(ok).toBe(false)
        expect(result.current.error).toBe('error.loadFailed')
        expect(opts.applyVilFile).not.toHaveBeenCalled()
      })
    }
  })

  // ---------------------------------------------------------------------------
  // clearError
  // ---------------------------------------------------------------------------

  describe('useFileIO – clearError', () => {
    it('clears a set error', async () => {
      mockSaveLayout.mockResolvedValueOnce({ success: false, error: 'disk full' })
      const opts = createHookOptions()
      const { result } = renderHook(() => useFileIO(opts))

      await act(async () => {
        await result.current.saveLayout()
      })
      expect(result.current.error).toBe('error.saveFailed')

      act(() => {
        result.current.clearError()
      })

      expect(result.current.error).toBeNull()
    })
  })
})
